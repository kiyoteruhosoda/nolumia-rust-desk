//! Signing in to assay from a desktop app, without any screen (RFC 8252: the system browser and
//! a loopback port, PKCE in place of a secret), and keeping the sign-in between launches
//! (encrypted for the current user on Windows).
//!
//! - [`SignInTarget`]: the app's client in assay, one per app.
//! - [`Auth`] / [`AssayAuth`]: signed in or not, sign in and out, and a fresh access token.
//!   Tests of what uses it put a fake in its place.
//! - Messages come in the app's language: [`set_english`].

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

pub mod auth;
pub mod signin;
pub mod store;
pub mod target;

use std::sync::atomic::{AtomicBool, Ordering};

pub use auth::{AssayAuth, Auth};
pub use target::SignInTarget;

static ENGLISH: AtomicBool = AtomicBool::new(false);

/// Make the messages this crate returns English (the app follows its UI language). Sign-in runs
/// on threads of its own, so this is for the whole process rather than one thread.
pub fn set_english(on: bool) {
    ENGLISH.store(on, Ordering::Relaxed);
}

pub(crate) fn english() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}

pub(crate) fn tr(ja: &str, en: &str) -> String {
    if english() { en } else { ja }.to_string()
}
