//! Where new versions come from and how they are put in place: [`NolumiaUpdate`] for real, a fake
//! in tests. Every call here may block on the network, so the plugin makes them on a thread of
//! its own.

use nolumia_update::{AppInfo, Feed, Installation, Release, StartupOptions};

/// A newer version in the feed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub version: String,
    /// What changed (Markdown), empty when the feed says nothing.
    pub notes: String,
    release: Release,
}

impl Found {
    pub fn new(release: Release) -> Found {
        Found {
            version: release.version.clone(),
            notes: release.notes.clone(),
            release,
        }
    }

    /// One made up from a version and notes, for tests.
    pub fn sample(version: &str, notes: &str) -> Found {
        Found::new(Release {
            version: version.to_string(),
            file_name: format!("Sample-{version}-full.nupkg"),
            sha256: String::new(),
            size: 0,
            notes: notes.to_string(),
        })
    }
}

pub trait Backend: Send + Sync {
    /// The version installed, `None` for a copy built by hand (it cannot update itself).
    fn installed_version(&self) -> Option<String>;
    /// A newer version, if the feed has one. `token` is the signed-in user's, when the feed
    /// wants one.
    fn check(&self, token: Option<&str>) -> Result<Option<Found>, String>;
    /// Fetches `found` next to the app, where it waits for the app to close.
    fn download(&self, found: &Found, token: Option<&str>) -> Result<(), String>;
    /// Swaps in what waits once this process has ended, and starts the app again if `restart`.
    fn apply_on_exit(&self, restart: bool) -> Result<(), String>;
}

/// The real thing: the nolumia-update library and a feed URL.
pub struct NolumiaUpdate {
    feed: &'static str,
    user_agent: String,
}

impl NolumiaUpdate {
    /// `feed` is the folder with `releases.win.json`, ending in `/`.
    pub fn new(feed: &'static str, user_agent: String) -> NolumiaUpdate {
        NolumiaUpdate { feed, user_agent }
    }

    fn feed(&self, token: Option<&str>) -> Feed {
        let feed = Feed::new(self.feed).header("User-Agent", self.user_agent.clone());
        match token {
            Some(token) => feed.bearer(token),
            None => feed,
        }
    }

    fn installation() -> Result<Installation, String> {
        Installation::current().ok_or_else(|| crate::not_installed().to_string())
    }
}

impl Backend for NolumiaUpdate {
    fn installed_version(&self) -> Option<String> {
        Installation::current().map(|i| i.version().to_string())
    }

    fn check(&self, token: Option<&str>) -> Result<Option<Found>, String> {
        Self::installation()?
            .check(&self.feed(token))
            .map(|found| found.map(Found::new))
            .map_err(|e| {
                crate::failed_to(
                    "新しい版を確かめられませんでした",
                    "Could not check for a new version",
                    &e,
                )
            })
    }

    fn download(&self, found: &Found, token: Option<&str>) -> Result<(), String> {
        Self::installation()?
            .download(&self.feed(token), &found.release)
            .map_err(|e| {
                crate::failed_to(
                    "新しい版を落とせませんでした",
                    "Could not download the new version",
                    &e,
                )
            })
    }

    fn apply_on_exit(&self, restart: bool) -> Result<(), String> {
        let args: Vec<String> = Vec::new();
        Self::installation()?
            .apply_on_exit(restart.then_some(args.as_slice()))
            .map(|_| ())
            .map_err(|e| {
                crate::failed_to(
                    "入れ替えを始められませんでした",
                    "Could not start installing",
                    &e,
                )
            })
    }
}

/// Must run first in `main`: installing, uninstalling and swapping in a new version start the app
/// with arguments of their own and expect it to exit. A version that waited (the app ended
/// without swapping it in) goes in now.
pub fn startup(app: &AppInfo) {
    nolumia_update::startup(
        app,
        StartupOptions {
            apply_pending_on_start: true,
        },
        |_| {},
    );
}
