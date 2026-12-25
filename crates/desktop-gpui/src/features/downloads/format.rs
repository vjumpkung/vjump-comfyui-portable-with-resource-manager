//! `format.ts`, `categories.ts` and the queue order: values as the downloads pages print them.

use gpui_kit::{App, SharedString};
use presentation::ipc::download_dto::{
    DownloadJobDto, DownloadStateDto, ProgressDto, SizeDto, SizeKindDto,
};

use crate::shared::i18n::{t, tf};

/// ComfyUI `models/` subfolders (REQUIREMENTS 4.6).
pub(super) const CATEGORIES: [&str; 18] = [
    "checkpoints",
    "diffusion_models",
    "text_encoders",
    "vae",
    "loras",
    "controlnet",
    "clip_vision",
    "embeddings",
    "upscale_models",
    "latent_upscale_models",
    "style_models",
    "hypernetworks",
    "photomaker",
    "gligen",
    "audio_encoders",
    "model_patches",
    "vae_approx",
    "diffusers",
];

/// Provider errors that the user fixes by adding or replacing a token in Settings.
pub(super) fn needs_token(code: &str) -> bool {
    matches!(code, "token_required" | "invalid_token")
}

pub(super) fn active(state: DownloadStateDto) -> bool {
    !matches!(
        state,
        DownloadStateDto::Completed | DownloadStateDto::Cancelled | DownloadStateDto::Failed
    )
}

/// Newest active work first, then history by last change.
pub(super) fn sorted(jobs: &[DownloadJobDto]) -> Vec<&DownloadJobDto> {
    let mut jobs: Vec<_> = jobs.iter().collect();
    jobs.sort_by(|a, b| {
        active(b.state).cmp(&active(a.state)).then_with(|| {
            if active(a.state) {
                a.created_at.total_cmp(&b.created_at)
            } else {
                b.updated_at.total_cmp(&a.updated_at)
            }
        })
    });
    jobs
}

/// `formatBytes`: binary units, one decimal above bytes.
pub(super) fn size(mut n: f64) -> String {
    if !n.is_finite() || n < 0. {
        return "0 B".into();
    }
    let mut i = 0;
    while n >= 1024. && i < 4 {
        n /= 1024.;
        i += 1
    }
    if i == 0 {
        format!("{n:.0} B")
    } else {
        format!("{n:.1} {}", ["B", "KiB", "MiB", "GiB", "TiB"][i])
    }
}

pub(super) fn file_size(cx: &App, total: &SizeDto) -> String {
    total.bytes.map_or_else(
        || t(cx, "downloads.unknownSize").to_string(),
        |bytes| {
            let estimate = if matches!(total.kind, SizeKindDto::Estimated) {
                "~"
            } else {
                ""
            };
            format!("{estimate}{}", size(bytes))
        },
    )
}

/// The size of a selection, or the words for an unknown one.
pub(super) fn total_size(cx: &App, bytes: f64) -> SharedString {
    if bytes > 0. {
        size(bytes).into()
    } else {
        t(cx, "downloads.sizeUnknownLowercase")
    }
}

fn eta(cx: &App, value: Option<f64>) -> SharedString {
    let Some(seconds) = value.filter(|n| n.is_finite()) else {
        return t(cx, "downloads.etaUnknown");
    };
    let n = seconds.round().max(0.) as u64;
    tf(
        cx,
        if n >= 3600 {
            "downloads.etaHours"
        } else if n >= 60 {
            "downloads.etaMinutes"
        } else {
            "downloads.etaSeconds"
        },
        &[
            ("hours", (n / 3600).into()),
            ("minutes", (n / 60 % 60).into()),
            ("seconds", (n % 60).into()),
        ],
    )
}

/// Percent complete; 0 while the total size is unknown.
pub(super) fn percent(bytes: f64, total: &SizeDto) -> f32 {
    total
        .bytes
        .filter(|total| *total > 0.)
        .map_or(0., |total| (100. * bytes / total).clamp(0., 100.) as f32)
}

/// `bytes / total · speed · ETA`, with an estimate marker for engines that cannot measure.
pub(super) fn progress_text(
    cx: &App,
    job: &DownloadJobDto,
    sample: Option<&ProgressDto>,
) -> String {
    let done = sample.map_or(job.bytes_done, |p| p.bytes);
    let total = sample.map_or(&job.size, |p| &p.total);
    let mut parts = vec![match total.bytes {
        Some(_) => format!("{} / {}", size(done), file_size(cx, total)),
        None => size(done),
    }];
    if job.state == DownloadStateDto::Downloading {
        if let Some(sample) = sample {
            parts.push(format!("{}/s", size(sample.bytes_per_second)));
            parts.push(eta(cx, sample.eta_seconds).to_string());
        }
        if job.estimated {
            parts.push(t(cx, "downloads.estimated").to_string());
        }
    }
    parts.join(" · ")
}

/// A quick hint for the provider chip while typing; the backend decides authoritatively.
pub(super) fn guess_provider(cx: &App, address: &str) -> Option<SharedString> {
    let parsed = url::Url::parse(address.trim()).ok()?;
    Some(match parsed.host_str().unwrap_or_default() {
        "civitai.com" | "civitai.green" | "civitai.red" => "CivitAI".into(),
        "huggingface.co" => "Hugging Face".into(),
        "drive.google.com" | "docs.google.com" | "drive.usercontent.google.com" => {
            "Google Drive".into()
        }
        _ => t(cx, "downloads.directLink"),
    })
}
