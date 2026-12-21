//! Bounded runtime logs and ordered subscriptions.
use crate::shared::logging::{redact, stable_prefix_len};
use application::comfy_runtime::*;
use async_trait::async_trait;
use file_rotate::{ContentLimit, FileRotate, compression::Compression, suffix::AppendCount};
use std::{
    collections::{HashMap, VecDeque},
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
};
use tokio::sync::mpsc;

const RING_BYTES: usize = 1 << 20;
const LINE_BYTES: usize = 64 << 10;
const PARTIAL_BYTES: usize = 4 << 10;
const QUEUE_EVENTS: usize = 64;
struct Subscriber {
    sender: mpsc::Sender<RuntimeEvent>,
    overflow: Arc<AtomicU64>,
}
#[derive(Default)]
struct State {
    cursor: u64,
    next_subscription: u64,
    status: RuntimeStatus,
    ring: VecDeque<LogChunk>,
    bytes: usize,
    subscribers: HashMap<u64, Subscriber>,
}
#[derive(Clone, Default)]
pub struct RuntimeLogHub {
    state: Arc<Mutex<State>>,
}
impl RuntimeLogHub {
    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|p| p.into_inner())
    }
    pub fn set_status(&self, status: RuntimeStatus) {
        let mut state = self.lock();
        state.cursor += 1;
        state.status = status.clone();
        let event = RuntimeEvent::State {
            cursor: state.cursor,
            status: Box::new(status),
        };
        deliver(&mut state, event);
    }
    pub fn status(&self) -> RuntimeStatus {
        self.lock().status.clone()
    }
    pub fn push(&self, session: &SessionId, text: &str) {
        let text = redact(text).into_owned();
        let mut state = self.lock();
        state.cursor += 1;
        let chunk = LogChunk {
            cursor: state.cursor,
            session: session.clone(),
            text,
        };
        state.bytes += chunk.text.len();
        state.ring.push_back(chunk.clone());
        while state.bytes > RING_BYTES {
            if let Some(removed) = state.ring.pop_front() {
                state.bytes -= removed.text.len();
            }
        }
        deliver(&mut state, RuntimeEvent::Log(chunk));
    }
    pub fn last_lines(&self, limit: usize) -> Vec<String> {
        let state = self.lock();
        let text = state
            .ring
            .iter()
            .map(|c| c.text.as_str())
            .collect::<String>();
        let lines: Vec<_> = text
            .split(['\r', '\n'])
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect();
        lines[lines.len().saturating_sub(limit)..].to_vec()
    }
}
fn deliver(state: &mut State, event: RuntimeEvent) {
    state.subscribers.retain(
        |_, subscriber| match subscriber.sender.try_send(event.clone()) {
            Ok(()) => true,
            Err(mpsc::error::TrySendError::Full(_)) => {
                subscriber.overflow.store(state.cursor, Ordering::SeqCst);
                false
            }
            Err(mpsc::error::TrySendError::Closed(_)) => false,
        },
    );
}
impl RuntimeEvents for RuntimeLogHub {
    fn subscribe(&self, after_cursor: Option<u64>) -> RuntimeSubscription {
        let (sender, receiver) = mpsc::channel(QUEUE_EVENTS);
        let overflow = Arc::new(AtomicU64::new(0));
        let mut state = self.lock();
        state.next_subscription += 1;
        let id = state.next_subscription;
        let earliest = state.ring.front().map_or(state.cursor, |c| c.cursor);
        let gap = after_cursor
            .is_some_and(|after| after > state.cursor || after.saturating_add(1) < earliest);
        let logs = state
            .ring
            .iter()
            .filter(|c| after_cursor.is_none_or(|after| c.cursor > after))
            .cloned()
            .collect();
        let _ = sender.try_send(RuntimeEvent::Snapshot {
            cursor: state.cursor,
            status: Box::new(state.status.clone()),
            logs,
            gap,
        });
        // Registration and the snapshot/replay boundary share this mutex with all publishers.
        if state.subscribers.len() < 32 {
            state.subscribers.insert(
                id,
                Subscriber {
                    sender,
                    overflow: overflow.clone(),
                },
            );
        } else {
            overflow.store(state.cursor.max(1), Ordering::SeqCst);
        }
        RuntimeSubscription {
            id,
            receiver: Box::new(Receiver {
                receiver,
                overflow,
                hub: self.clone(),
                id,
                gap_sent: false,
            }),
        }
    }
    fn unsubscribe(&self, id: u64) {
        self.lock().subscribers.remove(&id);
    }
}
impl RuntimeLogReader for RuntimeLogHub {
    fn last_lines(&self, limit: usize) -> Vec<String> {
        RuntimeLogHub::last_lines(self, limit)
    }
}
struct Receiver {
    receiver: mpsc::Receiver<RuntimeEvent>,
    overflow: Arc<AtomicU64>,
    hub: RuntimeLogHub,
    id: u64,
    gap_sent: bool,
}
#[async_trait]
impl RuntimeEventReceiver for Receiver {
    async fn next(&mut self) -> Option<RuntimeEvent> {
        if let Some(event) = self.receiver.recv().await {
            return Some(event);
        }
        let cursor = self.overflow.load(Ordering::SeqCst);
        if cursor > 0 && !self.gap_sent {
            self.gap_sent = true;
            return Some(RuntimeEvent::Gap { cursor });
        }
        None
    }
}
impl Drop for Receiver {
    fn drop(&mut self) {
        self.hub.unsubscribe(self.id);
    }
}

/// Per-stream assembler. A complete CR/LF record is redacted as a whole, so Unicode and secrets
/// fragmented between reads never leak. The stable prefix of a still-pending record (no possible
/// secret start, no incomplete escape sequence, valid UTF-8, at most `PARTIAL_BYTES`) is emitted
/// early so that progress bars, which tqdm draws after a `\r`, show immediately instead of one
/// update late. Overlong records are discarded as a whole rather than leaking a secret across a
/// truncation boundary.
#[derive(Default)]
struct Decoder {
    bytes: Vec<u8>,
    discarded: bool,
    /// Redacted start of the current record that has already been emitted.
    sent: String,
}
impl Decoder {
    fn feed(&mut self, bytes: &[u8], mut emit: impl FnMut(String)) {
        for &byte in bytes {
            if matches!(byte, b'\r' | b'\n') {
                if self.discarded {
                    emit(format!("[overlong log record omitted]{}", char::from(byte)));
                } else {
                    let line = String::from_utf8_lossy(&self.bytes);
                    let full = format!("{}{ending}", redact(&line), ending = char::from(byte));
                    emit(self.unsent(full));
                }
                self.bytes.clear();
                self.discarded = false;
                self.sent.clear();
            } else if !self.discarded {
                self.bytes.push(byte);
                if self.bytes.len() > LINE_BYTES {
                    self.bytes.clear();
                    self.discarded = true;
                }
            }
        }
    }
    /// Emits the stable part of the pending record that was not emitted yet.
    fn flush_partial(&mut self, mut emit: impl FnMut(String)) {
        if self.discarded || self.bytes.is_empty() || self.bytes.len() > PARTIAL_BYTES {
            return;
        }
        let valid = match std::str::from_utf8(&self.bytes) {
            Ok(text) => text,
            Err(error) => {
                std::str::from_utf8(&self.bytes[..error.valid_up_to()]).unwrap_or_default()
            }
        };
        let redacted = redact(&valid[..flushable_len(valid)]);
        if redacted.len() > self.sent.len() && redacted.starts_with(self.sent.as_str()) {
            emit(redacted[self.sent.len()..].to_owned());
            self.sent = redacted.into_owned();
        }
    }
    fn finish(&mut self, mut emit: impl FnMut(String)) {
        if self.discarded {
            emit("[overlong log record omitted]".into());
        } else if !self.bytes.is_empty() {
            let full = redact(&String::from_utf8_lossy(&self.bytes)).into_owned();
            let rest = self.unsent(full);
            // A prompt such as "Ready? " may already have been emitted in full.
            if !rest.is_empty() {
                emit(rest);
            }
        }
        self.bytes.clear();
        self.discarded = false;
        self.sent.clear();
    }
    /// The part of the finished record's redacted text that has not been emitted yet.
    fn unsent(&self, full: String) -> String {
        match full.strip_prefix(self.sent.as_str()) {
            Some(rest) => rest.to_owned(),
            // Only possible if a secret is registered while a record is half-emitted: restart on
            // a new line rather than publish inconsistent text.
            None => format!("\n{full}"),
        }
    }
}
/// Length of the longest prefix of `text` that is safe to emit before its record is complete.
fn flushable_len(text: &str) -> usize {
    let mut end = text.len();
    for _ in 0..8 {
        let next = complete_escape_len(&text[..stable_prefix_len(&text[..end])]);
        if next == end {
            return end;
        }
        end = next;
    }
    0
}
/// Length of `text` without a trailing incomplete escape sequence (CSI or OSC).
fn complete_escape_len(text: &str) -> usize {
    let mut end = text.len();
    if let Some(osc) = text.rfind("\x1b]")
        && !text[osc..].contains('\x07')
        && !text[osc..].contains("\x1b\\")
    {
        end = osc;
    }
    if let Some(escape) = text[..end].rfind('\x1b') {
        let after = &text.as_bytes()[escape + 1..end];
        let incomplete = match after.first() {
            None => true,
            Some(b'[') => after[1..].iter().all(|byte| (0x20..=0x3F).contains(byte)),
            Some(_) => false,
        };
        if incomplete {
            end = escape;
        }
    }
    end
}
struct SessionOutput {
    stdout: Decoder,
    stderr: Decoder,
    file: FileRotate<AppendCount>,
    failed: bool,
}
pub struct SessionLog {
    id: SessionId,
    hub: RuntimeLogHub,
    output: Mutex<SessionOutput>,
    directory: PathBuf,
}
impl SessionLog {
    pub fn open(
        directory: &Path,
        session: &RuntimeSession,
        hub: RuntimeLogHub,
    ) -> Result<Self, RuntimeError> {
        fs::create_dir_all(directory)
            .map_err(|_| RuntimeError::Failed("runtime log directory is unavailable".into()))?;
        let stamp: String = session
            .started_at
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .collect();
        let filename = format!("comfyui-{stamp}-{}.log", session.id.as_str());
        let path = directory.join(&filename);
        let file = FileRotate::new(
            path,
            AppendCount::new(3),
            ContentLimit::Bytes(10 << 20),
            Compression::None,
            None,
        );
        retain(directory, Some(&filename))?;
        Ok(Self {
            id: session.id.clone(),
            hub,
            output: Mutex::new(SessionOutput {
                stdout: Decoder::default(),
                stderr: Decoder::default(),
                file,
                failed: false,
            }),
            directory: directory.to_path_buf(),
        })
    }
    pub fn chunk(&self, stderr: bool, bytes: &[u8]) {
        let mut out = self.output.lock().unwrap_or_else(|p| p.into_inner());
        let mut records = Vec::new();
        let decoder = if stderr {
            &mut out.stderr
        } else {
            &mut out.stdout
        };
        decoder.feed(bytes, |text| records.push(text));
        decoder.flush_partial(|text| records.push(text));
        for record in records {
            self.record(&mut out, &record);
        }
    }
    fn record(&self, out: &mut SessionOutput, text: &str) {
        if out.file.write_all(text.as_bytes()).is_err() {
            out.failed = true;
        }
        self.hub.push(&self.id, text);
    }
    pub fn finish(&self) -> Result<(), RuntimeError> {
        let mut out = self.output.lock().unwrap_or_else(|p| p.into_inner());
        let mut records = Vec::new();
        out.stdout.finish(|text| records.push(text));
        out.stderr.finish(|text| records.push(text));
        for text in records {
            self.record(&mut out, &text);
        }
        if out.file.flush().is_err() {
            out.failed = true;
        }
        if out.failed {
            return Err(RuntimeError::Failed(
                "runtime logs could not be fully saved".into(),
            ));
        }
        retain(&self.directory, None)
    }
}
fn retain(directory: &Path, active: Option<&str>) -> Result<(), RuntimeError> {
    let mut groups: HashMap<String, Vec<PathBuf>> = HashMap::new();
    for entry in fs::read_dir(directory).map_err(|_| RuntimeError::Storage)? {
        let entry = entry.map_err(|_| RuntimeError::Storage)?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if !entry
            .file_type()
            .map_err(|_| RuntimeError::Storage)?
            .is_file()
            || !name.starts_with("comfyui-")
        {
            continue;
        }
        let Some((stem, suffix)) = name.split_once(".log") else {
            continue;
        };
        if !suffix.is_empty()
            && !suffix
                .strip_prefix('.')
                .is_some_and(|s| s.parse::<u8>().is_ok())
        {
            continue;
        }
        let key = format!("{stem}.log");
        if active == Some(key.as_str()) {
            continue;
        }
        groups.entry(key).or_default().push(entry.path());
    }
    let mut keys: Vec<_> = groups.keys().cloned().collect();
    keys.sort();
    for key in keys.iter().take(keys.len().saturating_sub(10)) {
        for path in &groups[key] {
            fs::remove_file(path).map_err(|_| RuntimeError::Storage)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use domain::comfy_runtime::{LaunchOptions, Revision};
    #[test]
    fn fragmented_unicode_secrets_and_carriage_returns() {
        let mut decoder = Decoder::default();
        let mut output = String::new();
        let text = "ไทย token=verysecret\rprogress\nlast";
        for byte in text.as_bytes() {
            decoder.feed(&[*byte], |s| output.push_str(&s));
        }
        decoder.finish(|s| output.push_str(&s));
        assert_eq!(output, "ไทย token=[REDACTED]\rprogress\nlast");
    }
    #[tokio::test]
    async fn slow_subscriber_gets_gap_and_reconnect_is_ordered() {
        let hub = RuntimeLogHub::default();
        let id = SessionId::new("s1").unwrap();
        let mut subscription = hub.subscribe(None);
        for _ in 0..100 {
            hub.push(&id, "hello\r");
        }
        let mut gap = false;
        while let Some(event) = subscription.receiver.next().await {
            if matches!(event, RuntimeEvent::Gap { .. }) {
                gap = true;
            }
        }
        assert!(gap);
        let mut resumed = hub.subscribe(Some(50));
        let Some(RuntimeEvent::Snapshot { cursor, logs, .. }) = resumed.receiver.next().await
        else {
            panic!();
        };
        assert_eq!(cursor, 100);
        assert_eq!(logs.first().unwrap().cursor, 51);
        hub.push(&id, "next\n");
        assert!(matches!(
            resumed.receiver.next().await,
            Some(RuntimeEvent::Log(LogChunk { cursor: 101, .. }))
        ));
    }
    #[test]
    fn ring_is_bounded_and_oversized_records_do_not_leak() {
        let hub = RuntimeLogHub::default();
        let id = SessionId::new("x").unwrap();
        for _ in 0..100 {
            hub.push(&id, &"x".repeat(64000));
        }
        assert!(hub.lock().bytes <= RING_BYTES);
        let mut decoder = Decoder::default();
        let mut out = String::new();
        decoder.feed(&vec![b'x'; LINE_BYTES + 1], |s| out.push_str(&s));
        decoder.feed(b"secret\n", |s| out.push_str(&s));
        assert_eq!(out, "[overlong log record omitted]\n");
    }
    #[test]
    fn progress_bar_is_shown_before_the_next_update() {
        let directory = tempfile::tempdir().unwrap();
        let hub = RuntimeLogHub::default();
        let session = RuntimeSession {
            id: SessionId::new("session-a").unwrap(),
            env_id: domain::environment::EnvId::new("env-a").unwrap(),
            interpreter: PathBuf::from("python"),
            checkout: directory.path().join("ComfyUI"),
            revision: Revision {
                commit: "a".repeat(40),
                tag: None,
                branch: None,
            },
            options: LaunchOptions::default(),
            started_at: "2026-10-16T00:00:00Z".into(),
            identity: None,
        };
        let log = SessionLog::open(directory.path(), &session, hub.clone()).unwrap();
        // tqdm writes `\r` before each bar, so the bar being drawn has no terminator yet.
        log.chunk(true, b"\r 50%|##   | 1/2 [00:01<00:01]");
        assert_eq!(
            hub.last_lines(1),
            vec![" 50%|##   | 1/2 [00:01<00:01]".to_string()]
        );
        log.chunk(true, b"\r100%|#####| 2/2 [00:02<00:00]");
        assert_eq!(
            hub.last_lines(1),
            vec!["100%|#####| 2/2 [00:02<00:00]".to_string()]
        );
        log.finish().unwrap();
    }
    #[test]
    fn partial_records_never_publish_what_complete_records_redact() {
        crate::shared::logging::register_secret("partial-flush-registered-secret");
        crate::shared::logging::register_secret("spaced partial secret");
        let corpus = [
            "ไทย token=verysecret\rprogress\nlast".to_owned(),
            "Authorization: Basic abc\r\nx".to_owned(),
            "Bearer xyz;".to_owned(),
            format!("hf_{} t", "a1B2c3D4e5".repeat(2) + "xyz12"),
            "hf_short x".to_owned(),
            "https://user:pa@ss@host/x".to_owned(),
            "X-Amz-Signature=s&sig=t ".to_owned(),
            "\x1b[32mgreen\x1b[0m\n".to_owned(),
            "\x1b[?25hX".to_owned(),
            "pre partial-flush-registered-secret post\n".to_owned(),
            "a spaced partial secret b\n".to_owned(),
        ];
        for text in &corpus {
            let mut baseline = String::new();
            let mut decoder = Decoder::default();
            for byte in text.as_bytes() {
                decoder.feed(&[*byte], |s| baseline.push_str(&s));
            }
            decoder.finish(|s| baseline.push_str(&s));

            let mut output = String::new();
            let mut decoder = Decoder::default();
            for byte in text.as_bytes() {
                let mut pieces = Vec::new();
                decoder.feed(&[*byte], |s| pieces.push(s));
                decoder.flush_partial(|s| pieces.push(s));
                for piece in pieces {
                    assert_eq!(complete_escape_len(&piece), piece.len(), "{piece:?}");
                    output.push_str(&piece);
                }
                assert!(
                    baseline.starts_with(&output),
                    "{output:?} is not a prefix of {baseline:?}"
                );
            }
            decoder.finish(|s| output.push_str(&s));
            assert_eq!(output, baseline);
        }
    }
    #[test]
    fn partial_flush_keeps_prompts_and_holds_possible_secret_starts() {
        let mut output = String::new();
        let mut decoder = Decoder::default();
        decoder.feed(b"Ready? ", |s| output.push_str(&s));
        decoder.flush_partial(|s| output.push_str(&s));
        assert_eq!(output, "Ready? ");
        decoder.finish(|s| output.push_str(&s));
        assert_eq!(output, "Ready? ");

        let mut output = String::new();
        let mut decoder = Decoder::default();
        decoder.feed(b"x hf_abc", |s| output.push_str(&s));
        decoder.flush_partial(|s| output.push_str(&s));
        assert_eq!(output, "x ");
        decoder.finish(|s| output.push_str(&s));
        assert_eq!(output, "x hf_abc");
    }
}
