//! Who is signed in. The real one ([`AssayAuth`]) signs in with assay in the browser and keeps the
//! refresh token encrypted in a file of the app's; tests of what uses it put a fake in its place.

use std::fs::{self, File, OpenOptions};
use std::path::{Path, PathBuf};

use crate::store::TokenStore;
use crate::target::SignInTarget;

pub trait Auth: Send + Sync {
    fn is_signed_in(&self) -> bool;
    /// Opens the browser and waits for the sign-in. Blocks: never on the UI thread.
    fn sign_in(&self) -> Result<(), String>;
    fn sign_out(&self);
    /// A fresh access token for the feed.
    fn access_token(&self) -> Result<String, String>;
}

pub struct AssayAuth {
    target: SignInTarget,
    /// The encrypted refresh token. A lock file sits beside it.
    path: PathBuf,
}

impl AssayAuth {
    /// Keeps the sign-in in `path`, such as `<config dir>/update-signin`.
    pub fn new(target: SignInTarget, path: PathBuf) -> AssayAuth {
        AssayAuth { target, path }
    }

    fn store(&self) -> TokenStore {
        TokenStore::new(self.path.clone())
    }

    fn lock_path(&self) -> PathBuf {
        self.path.with_extension("lock")
    }
}

impl Auth for AssayAuth {
    fn is_signed_in(&self) -> bool {
        self.store().load().is_some()
    }

    fn sign_in(&self) -> Result<(), String> {
        let tokens = crate::signin::sign_in(&self.target)?;
        let refresh = tokens.refresh_token.ok_or_else(|| {
            crate::tr(
                "ログインの返事にリフレッシュトークンがありません（offline_access が許されていない）",
                "The sign-in gave no refresh token (offline_access is not allowed)",
            )
        })?;
        with_token_lock(&self.lock_path(), || self.store().save(&refresh))
    }

    fn sign_out(&self) {
        self.store().clear();
    }

    /// Refresh tokens rotate, so the new one is stored right away.
    fn access_token(&self) -> Result<String, String> {
        with_token_lock(&self.lock_path(), || {
            let store = self.store();
            let Some(refresh) = store.load() else {
                return Err(crate::tr("ログインしていません", "Not signed in"));
            };
            let tokens = crate::signin::refresh(&self.target, &refresh)?;
            if let Some(new) = &tokens.refresh_token {
                store.save(new)?;
            }
            Ok(tokens.access_token)
        })
    }
}

/// Makes a second copy of the app wait while the refresh token is in use (renewing it twice at
/// once would invalidate one of them).
fn with_token_lock<T>(path: &Path, f: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let lock: File = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path)
        .map_err(|e| e.to_string())?;
    lock.lock().map_err(|e| e.to_string())?;
    let result = f();
    let _ = lock.unlock();
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signed_out_until_a_token_is_stored_and_out_again_after_sign_out() {
        let dir = tempfile::tempdir().unwrap();
        let auth = AssayAuth::new(crate::target::SAMPLE, dir.path().join("update-signin"));
        assert!(!auth.is_signed_in());
        assert!(auth.access_token().is_err());
        auth.store().save("refresh").unwrap();
        assert!(auth.is_signed_in());
        auth.sign_out();
        assert!(!auth.is_signed_in());
    }
}
