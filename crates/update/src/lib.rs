//! Updates as a plugin of the frame, with the nolumia-update library underneath.
//!
//! - Checks run a minute after start and every six hours, and on request (Help ▸ Check for
//!   updates). Automatic checks keep quiet when they cannot check; a requested one always answers.
//!   They go on while the window is hidden in the tray.
//! - A new version downloads on its own (a setting, on by default) and waits. Closing the app
//!   installs it, so the next start is the new version. Help ▸ Restart to update does it now, once
//!   closing would not ask about anything unsaved.
//! - The status bar says where it stands (a click downloads or restarts); Settings ▸ Updates shows
//!   this copy's version, when it last checked, the switch for downloading on its own, the buttons,
//!   and the new version's release notes.
//! - The feed may want a signed-in user (blobshare does): give the app's assay client, and Help
//!   offers signing in and out.

// Test code is outside the coding rules (tools/rules/check.py requires this exact list).
#![cfg_attr(
    test,
    allow(
        clippy::too_many_lines,
        clippy::excessive_nesting,
        clippy::too_many_arguments,
        clippy::fn_params_excessive_bools,
        clippy::struct_excessive_bools,
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::print_stdout,
        clippy::print_stderr
    )
)]

pub mod backend;
mod plugin;
mod view;

use std::time::{Duration, Instant};

use nolumia_desk::{tr, trf};

pub use backend::{Backend, Found, NolumiaUpdate, startup};
/// The app's assay client, when the feed wants a signed-in user.
pub use nolumia_signin::SignInTarget;
/// Who the app is, for installing and updating (nolumia-update).
pub use nolumia_update::AppInfo;
pub use plugin::{Status, UpdatePlugin};

pub const FIRST_CHECK_AFTER: Duration = Duration::from_secs(60);
pub const CHECK_EVERY: Duration = Duration::from_secs(6 * 60 * 60);

/// Whether an automatic check is due.
pub fn next_check_due(started: Instant, last_check: Option<Instant>, now: Instant) -> bool {
    match last_check {
        None => now.duration_since(started) >= FIRST_CHECK_AFTER,
        Some(last) => now.duration_since(last) >= CHECK_EVERY,
    }
}

pub(crate) fn not_installed() -> &'static str {
    tr(
        "更新は Setup か Portable の zip から入れた版でだけ使えます。この版は手で組み立てたものです。",
        "Updates work in a copy from the Setup or Portable zip. This copy was built by hand.",
    )
}

/// "Could not …: why" in the language in use.
pub(crate) fn failed_to(ja: &str, en: &str, why: &dyn std::fmt::Display) -> String {
    trf(format!("{ja}: {why}"), format!("{en}: {why}"))
}

/// How long ago, in words: "3 分前" / "3 minutes ago".
pub fn ago(seconds: u64) -> String {
    let (n, ja, en) = match seconds {
        0..60 => return tr("たった今", "just now").to_string(),
        60..3600 => (seconds / 60, "分", "minute"),
        3600..86_400 => (seconds / 3600, "時間", "hour"),
        _ => (seconds / 86_400, "日", "day"),
    };
    let plural = if n == 1 { "" } else { "s" };
    trf(format!("{n} {ja}前"), format!("{n} {en}{plural} ago"))
}

#[cfg(test)]
mod tests;
