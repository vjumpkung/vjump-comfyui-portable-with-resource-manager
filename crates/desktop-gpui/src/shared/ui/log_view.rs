//! `log-view.tsx`: a dark, selectable log that follows its tail.
//!
//! The web view is an xterm.js terminal. This one keeps the same terminal
//! behaviour the app relies on (carriage returns, 1500 lines of scrollback,
//! the four status colours) and shows the text in a read-only text area.

use std::{collections::VecDeque, ops::Range, rc::Rc};

use gpui_kit::base::input::{
    Copy, InputAccessibility, InputEditorStyle, SelectAll, TextDecoration, Textarea, TextareaState,
};
use gpui_kit::component::native_menu::NativeMenu;
use gpui_kit::prelude::*;
use gpui_kit::{
    App, Context, Entity, Focusable as _, HighlightStyle, Pixels, Role, Window, div, point, px,
};

use crate::shared::i18n::t;
use crate::shared::theme::{MONO_FONT, PaletteExt as _, RADIUS_XL, focus_ring, is_dark};

const SCROLLBACK: usize = 1500;

/// Removes terminal commands (`ESC …`) from `text`.
fn strip_escapes(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\x1b' {
            output.push(c);
            continue;
        }
        let rest = chars.clone();
        match chars.peek() {
            // An operating system command ends at BEL or `ESC \`.
            Some(']') => {
                chars.next();
                let after_introducer = chars.clone();
                let terminated = loop {
                    match chars.next() {
                        Some('\x07') => break true,
                        Some('\x1b') => break chars.next_if_eq(&'\\').is_some(),
                        Some(_) => {}
                        None => break false,
                    }
                };
                if !terminated {
                    chars = after_introducer;
                }
            }
            // A control sequence: parameters, intermediates, one final byte.
            Some('[') => {
                chars.next();
                let after_introducer = chars.clone();
                while chars.next_if(|c| matches!(c, '0'..='?')).is_some() {}
                while chars.next_if(|c| matches!(c, ' '..='/')).is_some() {}
                if chars.next_if(|c| matches!(c, '@'..='~')).is_none() {
                    chars = after_introducer;
                }
            }
            // Any other two character escape; a line break is left in place.
            Some('\n' | '\r' | '\u{2028}' | '\u{2029}') | None => {
                chars = rest;
                output.push(c);
            }
            Some(_) => {
                chars.next();
            }
        }
    }
    output
}

/// Terminal controls and nonprinting bytes removed, keeping tabs and line feeds.
pub fn plain_log(line: &str) -> String {
    strip_escapes(line)
        .chars()
        .filter(|&c| !c.is_control() || matches!(c, '\t' | '\n'))
        .collect()
}

/// Like [`plain_log`], but also keeping the carriage returns progress bars use.
pub fn plain_stream(text: &str) -> String {
    strip_escapes(text)
        .chars()
        .filter(|&c| !c.is_control() || matches!(c, '\t' | '\n' | '\r'))
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tone {
    Red,
    Yellow,
    Green,
    Cyan,
}

fn word_tone(word: &str) -> Option<Tone> {
    let is = |words: &[&str]| words.iter().any(|w| word.eq_ignore_ascii_case(w));
    if is(&[
        "error",
        "errors",
        "failed",
        "failure",
        "fatal",
        "exception",
        "traceback",
    ]) {
        Some(Tone::Red)
    } else if is(&["warn", "warning", "warnings", "deprecated"]) {
        Some(Tone::Yellow)
    } else if is(&[
        "success",
        "successful",
        "successfully",
        "completed",
        "done",
        "installed",
    ]) {
        Some(Tone::Green)
    } else if is(&["info"]) {
        Some(Tone::Cyan)
    } else {
        None
    }
}

/// The end of a percentage (`7%`, `99.5%`) starting at the digit at `start`.
fn percentage_end(text: &[u8], start: usize) -> Option<usize> {
    let digits = |from: usize| {
        text[from..]
            .iter()
            .take_while(|b| b.is_ascii_digit())
            .count()
    };
    let whole = digits(start);
    if !(1..=3).contains(&whole) {
        return None;
    }
    let mut end = start + whole;
    if text.get(end) == Some(&b'.') && digits(end + 1) > 0 {
        end += 1 + digits(end + 1);
    }
    (text.get(end) == Some(&b'%')).then_some(end + 1)
}

/// The byte ranges to colour, as `coloredLog` picks them.
fn highlights(text: &str) -> Vec<(Range<usize>, Tone)> {
    // `\b` in the web expressions separates ASCII word characters from the rest.
    let is_word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let bytes = text.as_bytes();
    let mut found = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        if !is_word(bytes[index]) {
            index += 1;
            continue;
        }
        if bytes[index].is_ascii_digit()
            && let Some(end) = percentage_end(bytes, index)
        {
            found.push((index..end, Tone::Cyan));
            index = end;
            continue;
        }
        let end = index + bytes[index..].iter().take_while(|&&b| is_word(b)).count();
        if let Some(tone) = word_tone(&text[index..end]) {
            found.push((index..end, tone));
        }
        index = end;
    }
    found
}

/// The few terminal behaviours the logs use: `\n` starts a line, `\r` returns
/// to its start and overwrites, tabs advance to the next eighth column.
#[derive(Debug, Default)]
struct Terminal {
    done: VecDeque<String>,
    current: Vec<char>,
    column: usize,
    /// Lines scrolled out since the last [`Self::take_dropped`].
    dropped: usize,
}

impl Terminal {
    fn put(&mut self, c: char) {
        match self.current.get_mut(self.column) {
            Some(cell) => *cell = c,
            None => self.current.push(c),
        }
        self.column += 1;
    }

    fn write(&mut self, text: &str) {
        for c in text.chars() {
            match c {
                '\n' => {
                    self.done.push_back(self.current.drain(..).collect());
                    self.column = 0;
                    if self.done.len() >= SCROLLBACK {
                        self.done.pop_front();
                        self.dropped += 1;
                    }
                }
                '\r' => self.column = 0,
                '\t' => {
                    let stop = (self.column / 8 + 1) * 8;
                    while self.column < stop {
                        match self.column < self.current.len() {
                            true => self.column += 1,
                            false => self.put(' '),
                        }
                    }
                }
                c => self.put(c),
            }
        }
    }

    fn text(&self) -> String {
        let mut text = String::new();
        for line in &self.done {
            text.push_str(line);
            text.push('\n');
        }
        text.extend(&self.current);
        text
    }

    fn is_empty(&self) -> bool {
        self.done.is_empty() && self.current.is_empty()
    }

    fn take_dropped(&mut self) -> usize {
        std::mem::take(&mut self.dropped)
    }
}

/// The longest suffix of `before` that starts `after`.
fn tail_overlap(before: &[String], after: &[String]) -> usize {
    (1..=before.len().min(after.len()))
        .rev()
        .find(|&size| before[before.len() - size..] == after[..size])
        .unwrap_or(0)
}

struct Snapshot {
    lines: Vec<String>,
    total: u64,
}

/// What to write to the terminal for the next snapshot of a list of lines.
#[derive(Debug, PartialEq, Eq)]
struct Update {
    reset: bool,
    text: String,
}

/// `LogView`: `total` counts every line ever produced; without it the new
/// snapshot is matched against the previous tail.
fn line_update(last: Option<&Snapshot>, lines: &[String], total: Option<u64>) -> Option<Update> {
    let overlap = match (last, total) {
        (None, _) => 0,
        (Some(last), None) => tail_overlap(&last.lines, lines) as i64,
        (Some(last), Some(total)) => lines.len() as i64 - (total as i64 - last.total as i64),
    };
    let count = lines.len() as i64;
    if overlap == count && count > 0 {
        return None;
    }
    let append = overlap > 0 && overlap <= count;
    let reset = !append && last.is_some_and(|last| !last.lines.is_empty());
    let next = &lines[if append { overlap as usize } else { 0 }..];
    let mut text = String::from(if append { "\r\n" } else { "" });
    let plain: Vec<String> = next.iter().map(|line| plain_log(line)).collect();
    text.push_str(&plain.join("\r\n"));
    (reset || !text.is_empty()).then_some(Update { reset, text })
}

/// `StreamLogView`: `text` is the retained tail of a stream of which `end`
/// bytes have been produced in all.
fn stream_update(last: Option<u64>, text: &str, end: u64) -> Option<Update> {
    if last == Some(end) {
        return None;
    }
    let added = match last {
        None => Some(text.len()),
        Some(last) => end
            .checked_sub(last)
            .and_then(|added| usize::try_from(added).ok())
            .filter(|&added| added <= text.len()),
    };
    let Some(added) = added else {
        // A whole buffer was lost between updates.
        return Some(Update {
            reset: true,
            text: plain_stream(text),
        });
    };
    let mut start = text.len() - added;
    while !text.is_char_boundary(start) {
        start -= 1;
    }
    (added > 0).then(|| Update {
        reset: false,
        text: plain_stream(&text[start..]),
    })
}

/// The byte length of the shared start of two strings, on a character boundary.
fn common_prefix(a: &str, b: &str) -> usize {
    let mut length = a.bytes().zip(b.bytes()).take_while(|(a, b)| a == b).count();
    while !a.is_char_boundary(length) {
        length -= 1;
    }
    length
}

/// A log view. Create it once with `cx.new` and feed it from the page; dropping
/// it (or [`Self::clear`]) starts over, as a new React key does.
///
/// ```ignore
/// let log = cx.new(|cx| LogView::lines(window, cx));
/// log.update(cx, |log, cx| log.set_lines(&lines, Some(total), window, cx));
/// // render: .child(log.clone())
/// ```
pub struct LogView {
    terminal: Terminal,
    snapshot: Option<Snapshot>,
    stream_end: Option<u64>,
    area: Entity<TextareaState>,
    /// What the text area holds.
    shown: String,
    label: &'static str,
    height: Pixels,
}

impl LogView {
    /// A 288px view of line snapshots, for setup and custom node operations.
    pub fn lines(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::new("setup.sanitizedLog", px(288.), window, cx)
    }

    /// A 320px view of a byte stream with progress bars. `label` is the
    /// translation key of its accessible name.
    pub fn stream(label: &'static str, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::new(label, px(320.), window, cx)
    }

    fn new(
        label: &'static str,
        height: Pixels,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let area = cx.new(|cx| {
            let mut state = TextareaState::new(window, cx);
            state.set_readonly(true, cx);
            state.on_context_menu(Rc::new(|_, _, position, window, cx| {
                NativeMenu::new()
                    .menu(t(cx, "common.copy"), Box::new(Copy))
                    .menu(t(cx, "common.selectAll"), Box::new(SelectAll))
                    .show(position, window, cx);
            }));
            state
        });
        Self {
            terminal: Terminal::default(),
            snapshot: None,
            stream_end: None,
            area,
            shown: String::new(),
            label,
            height,
        }
    }

    /// Shows the next snapshot of the lines, appending what is new. `total`
    /// counts every line produced so far, when the source knows it.
    pub fn set_lines(
        &mut self,
        lines: &[String],
        total: Option<u64>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let update = line_update(self.snapshot.as_ref(), lines, total);
        self.snapshot = Some(Snapshot {
            lines: lines.to_vec(),
            total: total.unwrap_or(lines.len() as u64),
        });
        self.apply(update, window, cx);
    }

    /// Shows the retained tail `text` of a stream of `end` bytes in all,
    /// appending what is new since the last call.
    pub fn set_stream(
        &mut self,
        text: &str,
        end: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let update = stream_update(self.stream_end, text, end);
        self.stream_end = Some(end);
        self.apply(update, window, cx);
    }

    /// Empties the view and forgets what it has seen.
    pub fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.snapshot = None;
        self.stream_end = None;
        self.apply(
            Some(Update {
                reset: true,
                text: String::new(),
            }),
            window,
            cx,
        );
    }

    /// The displayed text.
    pub fn text(&self) -> &str {
        &self.shown
    }

    fn apply(&mut self, update: Option<Update>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(update) = update else {
            return;
        };
        if update.reset {
            self.terminal = Terminal::default();
        }
        if !update.reset && update.text.is_empty() && !self.terminal.is_empty() {
            return;
        }
        self.terminal.write(&update.text);
        let text = self.terminal.text();
        let dropped = self.terminal.take_dropped();
        // Bytes that scrolled out of the front of what is on screen.
        let trimmed = if update.reset {
            self.shown.len()
        } else {
            self.shown
                .split_inclusive('\n')
                .take(dropped)
                .map(str::len)
                .sum()
        };
        let keep = common_prefix(&self.shown[trimmed..], &text);
        let old_length = self.shown.len() - trimmed;

        self.area.update(cx, |state, cx| {
            let bounds = state.input_bounds();
            let offset = state.scroll_offset();
            let line_height = state.line_height().unwrap_or(px(16.));
            let bottom = f64::from(f32::from(bounds.size.height - offset.y));
            let follow = update.reset
                || bounds.size.height == px(0.)
                || bottom >= state.content_height_f64() - f64::from(f32::from(line_height));
            let selection = state.selected_range();

            if trimmed > 0 {
                state.set_selected_range(0..trimmed, cx);
                state.replace("", window, cx);
            }
            if keep < old_length || keep < text.len() {
                state.set_selected_range(keep..old_length, cx);
                state.replace(text[keep..].to_string(), window, cx);
            }

            // Keep what the reader selected; otherwise leave the caret at the end.
            let shifted = |at: usize| at.saturating_sub(trimmed).min(text.len());
            let (start, end) = (shifted(selection.start), shifted(selection.end));
            if start < end && text.is_char_boundary(start) && text.is_char_boundary(end) {
                state.set_selected_range(start..end, cx);
            } else {
                state.set_selected_range(text.len()..text.len(), cx);
            }

            let y = if follow {
                // Past the end; the state clamps it after layout.
                px(-10_000_000.)
            } else {
                (offset.y + line_height * dropped as f32).min(px(0.))
            };
            state.set_scroll_offset(point(offset.x, y), cx);
        });

        self.shown = text;
        let p = cx.palette().log;
        let decorations = highlights(&self.shown)
            .into_iter()
            .map(|(range, tone)| {
                let color = match tone {
                    Tone::Red => p.red,
                    Tone::Yellow => p.yellow,
                    Tone::Green => p.green,
                    Tone::Cyan => p.cyan,
                };
                TextDecoration::new(
                    range,
                    HighlightStyle {
                        color: Some(color),
                        ..Default::default()
                    },
                )
            })
            .collect();
        self.area
            .update(cx, |state, cx| state.set_decorations(decorations, cx));
        cx.notify();
    }

    /// The accessible name, following the language.
    fn name(&self, cx: &App) -> gpui_kit::SharedString {
        t(cx, self.label)
    }
}

impl Render for LogView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = *cx.palette();
        let dark = is_dark(cx);
        let name = self.name(cx);
        self.area.update(cx, |state, _| {
            state.set_editor_style(InputEditorStyle {
                foreground: p.log.foreground,
                muted_foreground: p.log.foreground,
                background: p.code_bg,
                border: p.code_bg,
                selection: p.log.selection,
                caret: p.log.caret,
                ..Default::default()
            });
            state.set_accessibility(
                InputAccessibility::new(Some(Role::MultilineTextInput)).with_label(Some(name)),
            );
        });
        let focused = self.area.read(cx).focus_handle(cx).is_focused(window)
            && window.last_input_was_keyboard();
        div()
            .relative()
            .h(self.height)
            .w_full()
            .min_w_0()
            .rounded(RADIUS_XL)
            .border_1()
            .border_color(if dark { p.border } else { p.code_bg })
            .bg(p.code_bg)
            .p_4()
            .font_family(MONO_FONT)
            .text_size(px(12.))
            .line_height(px(16.))
            .text_color(p.log.foreground)
            .child(Textarea::new(&self.area))
            .when(focused, |this| {
                this.child(focus_ring(RADIUS_XL, px(1.), cx))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Snapshot, Terminal, Tone, Update, common_prefix, highlights, line_update, plain_log,
        plain_stream, stream_update,
    };

    fn lines(lines: &[&str]) -> Vec<String> {
        lines.iter().map(|line| line.to_string()).collect()
    }

    fn snapshot(text: &[&str], total: Option<u64>) -> Snapshot {
        Snapshot {
            total: total.unwrap_or(text.len() as u64),
            lines: lines(text),
        }
    }

    fn update(reset: bool, text: &str) -> Option<Update> {
        Some(Update {
            reset,
            text: text.into(),
        })
    }

    #[test]
    fn appends_only_new_stream_text_when_the_buffer_rolls() {
        let text = "x".repeat(256 * 1024);
        let end = text.len() as u64;
        assert_eq!(stream_update(None, &text, end), update(false, &text));
        assert_eq!(
            stream_update(Some(end), &text, end + 2),
            update(false, "xx")
        );
        let rolled = format!("{}\r10%", &text[4..]);
        assert_eq!(
            stream_update(Some(end + 2), &rolled, end + 6),
            update(false, "\r10%")
        );
        assert_eq!(stream_update(Some(end), &text, end), None);
    }

    #[test]
    fn rewrites_the_stream_when_a_whole_buffer_was_lost() {
        assert_eq!(stream_update(Some(5), "abc", 100), update(true, "abc"));
        assert_eq!(stream_update(Some(100), "abc", 3), update(true, "abc"));
    }

    #[test]
    fn appends_repeated_setup_lines_and_overlapping_node_tails() {
        let repeated = lines(&["a", "a"]);
        assert_eq!(
            line_update(None, &repeated, Some(500)),
            update(false, "a\r\na")
        );
        let last = snapshot(&["a", "a"], Some(500));
        assert_eq!(
            line_update(Some(&last), &repeated, Some(501)),
            update(false, "\r\na")
        );

        assert_eq!(
            line_update(None, &lines(&["a", "b"]), None),
            update(false, "a\r\nb")
        );
        let last = snapshot(&["a", "b"], None);
        assert_eq!(
            line_update(Some(&last), &lines(&["b", "c"]), None),
            update(false, "\r\nc")
        );
        let last = snapshot(&["b", "c"], None);
        assert_eq!(line_update(Some(&last), &lines(&["b", "c"]), None), None);
        assert_eq!(
            line_update(Some(&last), &lines(&["replacement"]), None),
            update(true, "replacement")
        );
    }

    #[test]
    fn colors_status_words_after_stripping_escape_sequences() {
        let text = plain_log("\x1b[2JERROR warning done\x1b]0;bad\x07");
        assert_eq!(text, "ERROR warning done");
        assert_eq!(
            highlights(&text),
            [
                (0..5, Tone::Red),
                (6..13, Tone::Yellow),
                (14..18, Tone::Green)
            ]
        );
    }

    #[test]
    fn colors_whole_words_and_percentages_only() {
        let tones = |text: &'static str| -> Vec<&'static str> {
            highlights(text)
                .into_iter()
                .map(|(range, _)| &text[range])
                .collect()
        };
        assert_eq!(
            tones("INFO 7% 99.5% 100%|"),
            ["INFO", "7%", "99.5%", "100%"]
        );
        assert_eq!(tones("errors_x information 1234% a5%"), Vec::<&str>::new());
        assert_eq!(tones("ข้อerrorไทย v1.5%"), ["error", "5%"]);
    }

    #[test]
    fn removes_terminal_commands_without_damaging_unicode() {
        assert_eq!(
            plain_log("\x1b[31mError\x1b[0m: โมเดล\r\n"),
            "Error: โมเดล\n"
        );
        assert_eq!(
            plain_log("\x1b]0;malicious title\x07package installed\x00"),
            "package installed"
        );
        assert_eq!(
            plain_log("\x1b]8;;https://untrusted.example\x1b\\click\x1b]8;;\x1b\\"),
            "click"
        );
        assert_eq!(
            plain_stream("50%\r100%\nไทย\t\x1b[31mred\x1b[0m"),
            "50%\r100%\nไทย\tred"
        );
        assert_eq!(plain_stream("\x1b]0;title\x07ok\x00\x08"), "ok");
        // Unterminated sequences lose only their introducer.
        assert_eq!(plain_log("a\x1b]title"), "atitle");
        assert_eq!(plain_log("a\x1b[1;\nb\x1b\nc\x1b"), "a1;\nb\nc");
    }

    #[test]
    fn a_carriage_return_overwrites_the_line() {
        let mut terminal = Terminal::default();
        terminal.write("progress 10%\rprogress 20%\r\ndone\ra\tb");
        assert_eq!(terminal.text(), "progress 20%\naone    b");
    }

    #[test]
    fn keeps_1500_lines_of_scrollback() {
        let mut terminal = Terminal::default();
        for line in 0..2000 {
            terminal.write(&format!("{line}\n"));
        }
        terminal.write("tail");
        let text = terminal.text();
        assert_eq!(text.lines().count(), 1500);
        assert!(text.starts_with("501\n"));
        assert!(text.ends_with("1999\ntail"));
        assert_eq!(terminal.take_dropped(), 501);
    }

    #[test]
    fn finds_the_shared_start_on_a_character_boundary() {
        assert_eq!(common_prefix("abc", "abd"), 2);
        // Both start with the same UTF-8 lead bytes.
        assert_eq!(common_prefix("ก", "ข"), 0);
        assert_eq!(common_prefix("", "x"), 0);
    }
}
