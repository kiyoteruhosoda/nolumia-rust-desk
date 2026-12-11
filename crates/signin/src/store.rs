//! Where the refresh token is kept between launches. On Windows it goes to the Credential Manager
//! of the current user (encrypted by Windows for that user, through the keyring crate, so no
//! Windows call is written by hand here); elsewhere it is a file only its owner can read.
//!
//! The store is named by a path in the app's settings folder, such as
//! `<config dir>/update-signin`: the file itself elsewhere, the credential's name on Windows.

use std::path::{Path, PathBuf};

pub struct TokenStore {
    path: PathBuf,
}

impl TokenStore {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    pub fn load(&self) -> Option<String> {
        sys::load(&self.path).filter(|t| !t.is_empty())
    }

    pub fn save(&self, token: &str) -> Result<(), String> {
        sys::save(&self.path, token)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn clear(&self) {
        sys::clear(&self.path);
    }
}

#[cfg(windows)]
mod sys {
    use std::path::Path;

    /// One credential per store: the path tells apps (and their stores) apart.
    fn entry(path: &Path) -> Option<keyring::Entry> {
        keyring::Entry::new("nolumia-signin", &path.to_string_lossy()).ok()
    }

    pub fn load(path: &Path) -> Option<String> {
        entry(path)?.get_password().ok()
    }

    pub fn save(path: &Path, token: &str) -> Result<(), String> {
        let failed = |e: &dyn std::fmt::Display| {
            format!(
                "{} {e}",
                crate::tr(
                    "ログインの控えを Windows に預けられません:",
                    "Windows could not keep the sign-in:",
                )
            )
        };
        let entry = keyring::Entry::new("nolumia-signin", &path.to_string_lossy())
            .map_err(|e| failed(&e))?;
        entry.set_password(token).map_err(|e| failed(&e))
    }

    pub fn clear(path: &Path) {
        if let Some(entry) = entry(path) {
            let _ = entry.delete_credential();
        }
    }
}

#[cfg(not(windows))]
mod sys {
    use std::path::Path;

    pub fn load(path: &Path) -> Option<String> {
        std::fs::read_to_string(path).ok()
    }

    pub fn save(path: &Path, token: &str) -> Result<(), String> {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        // Written beside it, readable only by its owner from the start, then renamed over it.
        let tmp = path.with_extension("tmp");
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&tmp)
            .map_err(|e| e.to_string())?;
        file.write_all(token.as_bytes())
            .map_err(|e| e.to_string())?;
        drop(file);
        std::fs::rename(&tmp, path).map_err(|e| e.to_string())
    }

    pub fn clear(path: &Path) {
        let _ = std::fs::remove_file(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_token_comes_back_and_clearing_forgets_it() {
        let dir = tempfile::tempdir().unwrap();
        let store = TokenStore::new(dir.path().join("deep").join("update-signin"));
        assert_eq!(store.load(), None);
        store.save("refresh-1").unwrap();
        assert_eq!(store.load().as_deref(), Some("refresh-1"));
        store.save("refresh-2").unwrap();
        assert_eq!(store.load().as_deref(), Some("refresh-2"));
        store.clear();
        assert_eq!(store.load(), None);
    }

    #[cfg(unix)]
    #[test]
    fn the_file_is_readable_by_its_owner_only() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("update-signin");
        TokenStore::new(path.clone()).save("refresh").unwrap();
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}
