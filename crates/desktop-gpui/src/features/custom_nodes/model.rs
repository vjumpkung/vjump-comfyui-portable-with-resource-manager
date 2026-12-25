//! `model.ts`: the rules of the page, without any view.

use std::cmp::Ordering;

use presentation::ipc::node_dto::*;

use crate::shared::local_time::{date_time, parse_utc};

/// Lists longer than this render only the visible window.
pub(super) const VIRTUALIZE_AFTER: usize = 200;
/// The backend accepts 1-128 reviewed plans per batch.
pub(super) const MAX_BATCH: usize = 128;
pub(super) const DASH: &str = "—";

pub(super) fn source_label(source: &NodeSourceDto, manual: &str) -> String {
    match source {
        NodeSourceDto::Registry { id, version, .. } => format!("{id}@{version}"),
        NodeSourceDto::Git {
            repository, commit, ..
        } => format!("{repository}@{commit}"),
        NodeSourceDto::Manual => manual.to_string(),
    }
}

/// The review names the whole trust namespace of a Registry release.
pub(super) fn registry_identity(
    id: &str,
    version: &str,
    publisher: Option<&str>,
    repository: Option<&str>,
    unknown: &str,
) -> String {
    let publisher = publisher
        .filter(|v| !v.trim().is_empty())
        .unwrap_or(unknown);
    let repository = repository
        .filter(|v| !v.trim().is_empty())
        .unwrap_or(unknown);
    format!("{id}@{version} · {publisher} · {repository}")
}

/// Why an update cannot start. Backend preparation rechecks everything.
pub(super) fn update_unavailable(node: &InstalledNodeDto, repair: bool) -> Option<&'static str> {
    if repair {
        Some("customNodes.reason.repairFirst")
    } else if node.single_file {
        Some("customNodes.reason.singleFileUpdate")
    } else if matches!(node.source, NodeSourceDto::Manual) {
        Some("customNodes.reason.manualUpdate")
    } else if node.conflict {
        Some("customNodes.reason.diskConflict")
    } else if node.dirty == Some(true) {
        Some("customNodes.reason.localChanges")
    } else {
        None
    }
}

pub(super) fn retry_unavailable(node: &InstalledNodeDto) -> Option<&'static str> {
    if node.single_file {
        Some("customNodes.reason.singleFileDependencies")
    } else if node.conflict {
        Some("customNodes.reason.diskConflict")
    } else if node.dependencies == DependencyStateDto::Ok {
        Some("customNodes.reason.dependenciesInstalled")
    } else {
        None
    }
}

pub(super) fn git_refusals(status: &NodeGitStatusDto) -> Vec<&'static str> {
    let mut refusals = Vec::new();
    if status.dirty {
        refusals.push("customNodes.reason.localChanges");
    }
    if status.unfinished_operation {
        refusals.push("customNodes.reason.unfinishedGit");
    }
    if status.ahead > 0. && status.behind > 0. {
        refusals.push("customNodes.reason.diverged");
    }
    refusals
}

/// Detached or upstream-less: the update needs an explicit branch, tag or commit.
pub(super) fn needs_reference(status: &NodeGitStatusDto) -> bool {
    status.branch.is_none() || !status.has_upstream
}

/// The `HTTPS_URL` expression of `install-dialog.tsx`.
pub(super) fn is_https_url(value: &str) -> bool {
    let Some((scheme, rest)) = value.split_once("://") else {
        return false;
    };
    let Some((host, path)) = rest.split_once('/') else {
        return false;
    };
    scheme.eq_ignore_ascii_case("https")
        && !host.is_empty()
        && !path.is_empty()
        && !rest.chars().any(char::is_whitespace)
}

/// `localeCompare` with `numeric: true`: digit runs compare by value, the rest without case.
pub(super) fn natural_cmp(a: &str, b: &str) -> Ordering {
    fn run(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> String {
        let mut digits = String::new();
        while let Some(c) = chars.peek().copied().filter(char::is_ascii_digit) {
            digits.push(c);
            chars.next();
        }
        digits.trim_start_matches('0').to_string()
    }
    let mut left = a.chars().peekable();
    let mut right = b.chars().peekable();
    loop {
        match (left.peek().copied(), right.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, _) => return Ordering::Less,
            (_, None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let (x, y) = (run(&mut left), run(&mut right));
                match x.len().cmp(&y.len()).then_with(|| x.cmp(&y)) {
                    Ordering::Equal => {}
                    other => return other,
                }
            }
            (Some(x), Some(y)) => match x.to_lowercase().cmp(y.to_lowercase()) {
                Ordering::Equal => {
                    left.next();
                    right.next();
                }
                other => return other,
            },
        }
    }
}

/// `source` is `all`, `registry`, `git` or `manual`; `enabled` is `all`, `enabled` or
/// `disabled`. Disabled nodes are included by default.
pub(super) fn filter_nodes<'a>(
    nodes: &'a [InstalledNodeDto],
    text: &str,
    source: &str,
    enabled: &str,
    manual: &str,
) -> Vec<&'a InstalledNodeDto> {
    let needle = text.trim().to_lowercase();
    let mut visible: Vec<_> = nodes
        .iter()
        .filter(|node| {
            let kind = match node.source {
                NodeSourceDto::Registry { .. } => "registry",
                NodeSourceDto::Git { .. } => "git",
                NodeSourceDto::Manual => "manual",
            };
            (source == "all" || source == kind)
                && (enabled == "all" || node.enabled == (enabled == "enabled"))
                && (needle.is_empty()
                    || node.name.to_lowercase().contains(&needle)
                    || node.id.to_lowercase().contains(&needle)
                    || source_label(&node.source, manual)
                        .to_lowercase()
                        .contains(&needle))
        })
        .collect();
    visible.sort_by(|a, b| natural_cmp(&a.name, &b.name).then_with(|| a.id.cmp(&b.id)));
    visible
}

pub(super) fn node_version(node: &InstalledNodeDto) -> String {
    match &node.source {
        NodeSourceDto::Registry { version, .. } => version.clone(),
        NodeSourceDto::Git { commit, .. } => commit.chars().take(10).collect(),
        NodeSourceDto::Manual => DASH.into(),
    }
}

pub(super) fn node_branch(node: &InstalledNodeDto, detached: &str) -> String {
    match &node.source {
        NodeSourceDto::Git { branch, .. } => branch.clone().unwrap_or_else(|| detached.into()),
        _ => DASH.into(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum GitHealth {
    Clean,
    Dirty,
    Unknown,
    NotGit,
}

pub(super) fn git_health(node: &InstalledNodeDto) -> GitHealth {
    match (&node.source, node.dirty) {
        (NodeSourceDto::Git { .. }, None) => GitHealth::Unknown,
        (NodeSourceDto::Git { .. }, Some(true)) => GitHealth::Dirty,
        (NodeSourceDto::Git { .. }, Some(false)) => GitHealth::Clean,
        _ => GitHealth::NotGit,
    }
}

pub(super) fn repository_of(node: &InstalledNodeDto) -> Option<&str> {
    match &node.source {
        NodeSourceDto::Git { repository, .. } => Some(repository),
        NodeSourceDto::Registry { repository, .. } => repository.as_deref(),
        NodeSourceDto::Manual => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FailureKind {
    ComfyuiRunning,
    EnvironmentInUse,
    Busy,
    Stale,
    Consent,
    GitRefused,
    GitUnavailable,
    UpToDate,
    Dependencies,
    Recovery,
    RegistryRefused,
    Refusal,
    Uncertain,
    Cancelled,
    Other,
}

impl FailureKind {
    pub fn of(code: &str) -> Self {
        match code {
            "comfyui_running" => Self::ComfyuiRunning,
            "environment_process_running" => Self::EnvironmentInUse,
            "maintenance_busy" | "node_operation_running" => Self::Busy,
            "node_plan_stale" => Self::Stale,
            "node_consent_required" => Self::Consent,
            "node_git_refused" => Self::GitRefused,
            "node_git_unavailable" => Self::GitUnavailable,
            "node_up_to_date" => Self::UpToDate,
            "node_dependencies_failed" | "pin_drift" | "environment_not_usable" => {
                Self::Dependencies
            }
            "node_recovery_required" => Self::Recovery,
            "registry_refused" => Self::RegistryRefused,
            "node_resolution_failed"
            | "node_unsafe_source"
            | "node_target_exists"
            | "node_ambiguous_reference" => Self::Refusal,
            "transport" => Self::Uncertain,
            "cancelled" => Self::Cancelled,
            _ => Self::Other,
        }
    }

    pub fn guidance(self) -> Option<&'static str> {
        Some(match self {
            Self::ComfyuiRunning => "customNodes.guidance.comfyuiRunning",
            // The backend message already says to close the program and retry.
            Self::EnvironmentInUse | Self::Other => return None,
            Self::Busy => "customNodes.guidance.busy",
            Self::Stale => "customNodes.guidance.stale",
            Self::Consent => "customNodes.guidance.consent",
            Self::GitRefused => "customNodes.guidance.gitRefused",
            Self::GitUnavailable => "customNodes.guidance.gitUnavailable",
            Self::UpToDate => "customNodes.guidance.upToDate",
            Self::Dependencies => "customNodes.guidance.dependencies",
            Self::Recovery => "customNodes.guidance.recovery",
            Self::RegistryRefused => "customNodes.guidance.registryRefused",
            Self::Refusal => "customNodes.guidance.refusal",
            Self::Uncertain => "customNodes.guidance.uncertain",
            Self::Cancelled => "customNodes.guidance.cancelled",
        })
    }

    /// Refused before anything ran: the review is kept and the request can be repeated.
    pub fn keeps_review(self) -> bool {
        matches!(
            self,
            Self::Consent | Self::ComfyuiRunning | Self::EnvironmentInUse | Self::Busy
        )
    }
}

/// `Intl.NumberFormat('en-US')` for the registry's counts.
pub(super) fn format_count(value: Option<f64>) -> String {
    let Some(value) = value else {
        return DASH.into();
    };
    let digits = format!("{:.0}", value.abs());
    let mut out = String::new();
    for (index, c) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    if value < 0. { format!("-{out}") } else { out }
}

/// The backend sends RFC 3339 in UTC. Anything else is shown as it came.
pub(super) fn format_fetched(value: &str) -> String {
    parse_utc(value)
        .and_then(date_time)
        .unwrap_or_else(|| value.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(name: &str, source: NodeSourceDto) -> InstalledNodeDto {
        InstalledNodeDto {
            id: name.to_lowercase(),
            name: name.into(),
            enabled: true,
            single_file: false,
            source,
            origin: OriginDto::App,
            dependencies: DependencyStateDto::Ok,
            conflict: false,
            dirty: None,
        }
    }

    fn git() -> NodeSourceDto {
        NodeSourceDto::Git {
            repository: "https://example.org/node".into(),
            commit: "0123456789abcdef".into(),
            branch: None,
        }
    }

    fn status() -> NodeGitStatusDto {
        NodeGitStatusDto {
            commit: "abc".into(),
            branch: Some("main".into()),
            dirty: false,
            unfinished_operation: false,
            ahead: 0.,
            behind: 0.,
            has_upstream: true,
            status: String::new(),
        }
    }

    #[test]
    fn registry_review_shows_the_trust_namespace() {
        assert_eq!(
            registry_identity(
                "id",
                "1",
                Some("org"),
                Some("https://example.org/repo"),
                "?"
            ),
            "id@1 · org · https://example.org/repo"
        );
        assert_eq!(
            registry_identity("id", "1", Some(" "), None, "?"),
            "id@1 · ? · ?"
        );
    }

    #[test]
    fn excludes_manual_single_file_conflicting_and_known_dirty_nodes_from_updates() {
        assert_eq!(update_unavailable(&node("A", git()), false), None);
        assert!(update_unavailable(&node("A", git()), true).is_some());
        assert!(update_unavailable(&node("A", NodeSourceDto::Manual), false).is_some());
        for change in [
            |n: &mut InstalledNodeDto| n.single_file = true,
            |n: &mut InstalledNodeDto| n.conflict = true,
            |n: &mut InstalledNodeDto| n.dirty = Some(true),
        ] {
            let mut n = node("A", git());
            change(&mut n);
            assert!(update_unavailable(&n, false).is_some());
        }
    }

    #[test]
    fn refuses_dirty_unfinished_and_diverged_repositories_and_asks_for_a_target() {
        let mut value = status();
        assert!(git_refusals(&value).is_empty() && !needs_reference(&value));
        value.dirty = true;
        value.unfinished_operation = true;
        value.ahead = 1.;
        value.behind = 2.;
        assert_eq!(git_refusals(&value).len(), 3);
        value.has_upstream = false;
        assert!(needs_reference(&value));
        value.has_upstream = true;
        value.branch = None;
        assert!(needs_reference(&value));
    }

    #[test]
    fn filters_by_text_source_and_state_and_sorts_names_numerically() {
        let mut disabled = node("Node 10", NodeSourceDto::Manual);
        disabled.enabled = false;
        let nodes = vec![disabled, node("node 9", git())];
        let names = |text: &str, source: &str, enabled: &str| {
            filter_nodes(&nodes, text, source, enabled, "Manual")
                .iter()
                .map(|n| n.name.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(names("", "all", "all"), ["node 9", "Node 10"]);
        assert_eq!(names("", "git", "all"), ["node 9"]);
        assert_eq!(names("", "all", "disabled"), ["Node 10"]);
        assert_eq!(names("EXAMPLE.org", "all", "all"), ["node 9"]);
        assert_eq!(names("manual", "all", "all"), ["Node 10"]);
        assert!(names("", "registry", "all").is_empty());
    }

    #[test]
    fn maps_codes_to_behaviour_and_keeps_zero_distinct_from_unknown() {
        assert_eq!(FailureKind::of("pin_drift"), FailureKind::Dependencies);
        assert_eq!(FailureKind::of("mystery"), FailureKind::Other);
        assert!(FailureKind::of("comfyui_running").keeps_review());
        assert!(!FailureKind::of("node_plan_stale").keeps_review());
        assert_eq!(format_count(None), DASH);
        assert_eq!(format_count(Some(0.)), "0");
        assert_eq!(format_count(Some(1_234_567.)), "1,234,567");
        assert_eq!(format_fetched("yesterday"), "yesterday");
    }

    #[test]
    fn a_repository_url_needs_https_a_host_and_a_path() {
        assert!(is_https_url("https://github.com/owner/repository"));
        assert!(is_https_url("HTTPS://host/x"));
        for bad in [
            "",
            "https://",
            "https://host",
            "https://host/",
            "http://host/x",
            "https://ho st/x",
            "git@github.com:owner/repository",
        ] {
            assert!(!is_https_url(bad), "{bad}");
        }
    }
}
