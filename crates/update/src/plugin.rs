//! The plugin: commands, the work on its own thread, and what the status bar says.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use nolumia_desk::i18n::{Lang, lang};
use nolumia_desk::{
    Action, Actions, CommandSpec, Cx, DocumentView, FLY_AWAY, Plugin, PluginInfo, tr, trf,
};
use nolumia_signin::{AssayAuth, Auth, SignInTarget};

use crate::backend::{Backend, Found, NolumiaUpdate};
use crate::{FIRST_CHECK_AFTER, next_check_due, not_installed};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Idle,
    SigningIn,
    Checking,
    UpToDate,
    /// Found, and waits for the user to download it (downloading on its own is off).
    Available(String),
    Downloading(String),
    /// Downloaded; installs when the app closes.
    Ready(String),
    /// The app is closing to restart as this version.
    Installing(String),
    Failed(String),
}

pub(crate) enum Done {
    SignedIn(Result<(), String>),
    Checked {
        asked: bool,
        result: Result<Option<Found>, String>,
    },
    Downloaded {
        asked: bool,
        result: Result<(), String>,
    },
}

/// Where restarting to update is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Restart {
    /// Chosen at this time: the rocket flies out of its toolbar button (and the status bar
    /// says so) for [`FLY_AWAY`] before the app is asked to close.
    Flying(Instant),
    /// The app has been asked to close.
    Closing,
}

/// When it checked.
pub(crate) struct Schedule {
    pub(crate) started: Instant,
    pub(crate) last: Option<Instant>,
    /// The wall clock time of the last check, kept between runs, for "last checked".
    pub(crate) at: Option<SystemTime>,
}

pub struct UpdatePlugin {
    pub(crate) app_title: &'static str,
    pub(crate) backend: Arc<dyn Backend>,
    /// `None` when the feed is open to anyone.
    pub(crate) auth: Option<Arc<dyn Auth>>,
    pub(crate) signed_in: bool,
    /// The version installed, asked once.
    pub(crate) installed: Option<String>,
    pub(crate) status: Status,
    pub(crate) found: Option<Found>,
    /// The version last announced, so one is announced once.
    pub(crate) announced: Option<String>,
    pub(crate) schedule: Schedule,
    /// The setting: download a new version as soon as it is found.
    pub(crate) auto_download: bool,
    /// The tab ending the app now would stop to ask about, if any.
    pub(crate) unsaved_tab: Option<String>,
    /// Restart to update was chosen: the new version starts after the app closes.
    pub(crate) restart: Option<Restart>,
    pub(crate) work: Option<Receiver<Done>>,
    pub(crate) ctx: Option<egui::Context>,
}

impl UpdatePlugin {
    /// The real thing. `feed` is the folder with `releases.win.json` (ending in `/`); `signin`
    /// is the app's assay client when the feed wants a signed-in user, kept in
    /// `<config_dir>/update-signin`.
    pub fn new(
        app: &nolumia_update::AppInfo,
        version: &'static str,
        feed: &'static str,
        signin: Option<SignInTarget>,
        config_dir: PathBuf,
    ) -> UpdatePlugin {
        let user_agent = format!("{}/{version}", app.title);
        let auth = signin.map(|target| {
            Arc::new(AssayAuth::new(target, config_dir.join("update-signin"))) as Arc<dyn Auth>
        });
        Self::with(
            app.title,
            Arc::new(NolumiaUpdate::new(feed, user_agent)),
            auth,
        )
    }

    /// With any backend and sign-in: tests give fakes.
    pub fn with(
        app_title: &'static str,
        backend: Arc<dyn Backend>,
        auth: Option<Arc<dyn Auth>>,
    ) -> UpdatePlugin {
        UpdatePlugin {
            app_title,
            installed: backend.installed_version(),
            backend,
            signed_in: auth.as_ref().is_some_and(|a| a.is_signed_in()),
            auth,
            status: Status::Idle,
            found: None,
            announced: None,
            schedule: Schedule {
                started: Instant::now(),
                last: None,
                at: None,
            },
            auto_download: true,
            unsaved_tab: None,
            restart: None,
            work: None,
            ctx: None,
        }
    }

    pub fn status(&self) -> &Status {
        &self.status
    }

    /// The version found in the feed, with its release notes.
    pub fn found(&self) -> Option<&Found> {
        self.found.as_ref()
    }

    pub(crate) fn busy(&self) -> bool {
        self.work.is_some()
    }

    /// Whether it may check: a copy that can update itself, signed in if the feed wants it.
    pub(crate) fn can_check(&self) -> bool {
        self.installed.is_some() && (self.auth.is_none() || self.signed_in)
    }

    /// Runs `job` off the UI thread and wakes the UI when it is done.
    fn spawn(&mut self, job: impl FnOnce() -> Done + Send + 'static) {
        let (tx, rx) = channel();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(job());
            if let Some(ctx) = ctx {
                ctx.request_repaint();
            }
        });
        self.work = Some(rx);
    }

    fn token(auth: Option<&Arc<dyn Auth>>) -> Result<Option<String>, String> {
        auth.map(|a| a.access_token()).transpose()
    }

    pub(crate) fn start_check(&mut self, asked: bool) {
        if self.busy() {
            return;
        }
        self.schedule.last = Some(Instant::now());
        self.schedule.at = Some(SystemTime::now());
        self.status = Status::Checking;
        let (backend, auth) = (self.backend.clone(), self.auth.clone());
        self.spawn(move || Done::Checked {
            asked,
            result: Self::token(auth.as_ref()).and_then(|t| backend.check(t.as_deref())),
        });
    }

    pub(crate) fn start_download(&mut self, found: Found, asked: bool) {
        if self.busy() {
            return;
        }
        self.status = Status::Downloading(found.version.clone());
        self.found = Some(found.clone());
        let (backend, auth) = (self.backend.clone(), self.auth.clone());
        self.spawn(move || Done::Downloaded {
            asked,
            result: Self::token(auth.as_ref()).and_then(|t| backend.download(&found, t.as_deref())),
        });
    }

    fn start_sign_in(&mut self) {
        let Some(auth) = self.auth.clone() else {
            return;
        };
        if self.busy() {
            return;
        }
        self.status = Status::SigningIn;
        self.spawn(move || Done::SignedIn(auth.sign_in()));
    }

    fn sign_out(&mut self, cx: &mut Cx<'_>) {
        if let Some(auth) = &self.auth {
            auth.sign_out();
        }
        self.signed_in = false;
        // A version already downloaded still installs on closing.
        if !self.is_ready() {
            self.found = None;
            self.status = Status::Idle;
        }
        cx.actions.info(tr(
            "更新のログインを解除しました。",
            "Signed out of updates.",
        ));
    }

    /// A downloaded version is waiting for the app to close.
    pub(crate) fn is_ready(&self) -> bool {
        matches!(self.status, Status::Ready(_) | Status::Installing(_))
    }

    fn download_found(&mut self, cx: &mut Cx<'_>) {
        match (&self.status, self.found.clone()) {
            (Status::Available(_) | Status::Failed(_), Some(found)) => {
                self.start_download(found, true);
            }
            _ => cx.actions.info(tr(
                "落とす新しい版はありません。先に更新を確かめてください。",
                "There is no new version to download. Check for updates first.",
            )),
        }
    }

    fn restart_to_update(&mut self, cx: &mut Cx<'_>) {
        let version = match &self.status {
            Status::Ready(v) | Status::Installing(v) => v.clone(),
            Status::Downloading(v) => {
                cx.actions.info(trf(
                    format!(
                        "{} {v} をまだダウンロードしています。少し待ってからもう一度どうぞ。",
                        self.app_title
                    ),
                    format!(
                        "{} {v} is still downloading. Try again in a moment.",
                        self.app_title
                    ),
                ));
                return;
            }
            _ => {
                cx.actions.info(tr(
                    "入れる新しい版はありません。先に更新を確かめてください。",
                    "There is no new version to install. Check for updates first.",
                ));
                return;
            }
        };
        if let Some(tab) = &self.unsaved_tab {
            cx.actions.error(trf(
                format!(
                    "先に「{tab}」を保存するか閉じてから、再起動して {version} を入れてください。"
                ),
                format!("Save or close \"{tab}\" first, then restart to install {version}."),
            ));
            return;
        }
        self.restart = Some(Restart::Flying(Instant::now()));
        self.status = Status::Installing(version);
        if let Some(ctx) = &self.ctx {
            ctx.request_repaint();
        }
    }

    /// Something is under way: shown with a spinner.
    pub(crate) fn working(&self) -> bool {
        matches!(
            self.status,
            Status::SigningIn | Status::Checking | Status::Downloading(_) | Status::Installing(_)
        )
    }

    pub(crate) fn finish(&mut self, done: Done, cx: &mut Cx<'_>) {
        match done {
            Done::SignedIn(Ok(())) => {
                self.signed_in = true;
                self.status = Status::Idle;
                cx.actions.info(trf(
                    format!(
                        "ログインしました。{} の新しい版を探します。",
                        self.app_title
                    ),
                    format!(
                        "Signed in. {} will now look for new versions.",
                        self.app_title
                    ),
                ));
                self.work = None;
                self.start_check(true);
            }
            Done::SignedIn(Err(why)) => {
                self.status = Status::Failed(why.clone());
                cx.actions.error(why);
            }
            Done::Checked { asked, result } => self.finish_check(asked, result, cx),
            Done::Downloaded { asked, result } => self.finish_download(asked, result, cx),
        }
    }

    fn finish_check(
        &mut self,
        asked: bool,
        result: Result<Option<Found>, String>,
        cx: &mut Cx<'_>,
    ) {
        match result {
            Ok(Some(found)) if self.auto_download => {
                if asked {
                    cx.actions.info(trf(
                        format!(
                            "{} {} をダウンロードしています…",
                            self.app_title, found.version
                        ),
                        format!("Downloading {} {}…", self.app_title, found.version),
                    ));
                }
                self.start_download(found, asked);
            }
            Ok(Some(found)) => {
                let version = found.version.clone();
                self.status = Status::Available(version.clone());
                self.found = Some(found);
                if asked || self.announced.as_deref() != Some(version.as_str()) {
                    cx.actions.info(trf(
                        format!("{} {version} があります。ステータスバーか ヘルプ ▸ 新しい版をダウンロード で入れられます。", self.app_title),
                        format!("{} {version} is available. Get it from the status bar or Help ▸ Download the new version.", self.app_title),
                    ));
                }
                self.announced = Some(version);
            }
            Ok(None) => {
                self.status = Status::UpToDate;
                self.found = None;
                if asked {
                    cx.actions.info(trf(
                        format!("{} は最新です。", self.app_title),
                        format!("{} is up to date.", self.app_title),
                    ));
                }
            }
            Err(why) => self.failed(asked, why, cx),
        }
    }

    fn finish_download(&mut self, asked: bool, result: Result<(), String>, cx: &mut Cx<'_>) {
        if let Err(why) = result {
            self.failed(asked, why, cx);
            return;
        }
        let Some(version) = self.found.as_ref().map(|f| f.version.clone()) else {
            return;
        };
        self.status = Status::Ready(version.clone());
        if asked || self.announced.as_deref() != Some(version.as_str()) {
            cx.actions.info(trf(
                format!("{} {version} の用意ができました。閉じると入ります（ステータスバーか ヘルプ ▸ 再起動して更新 ならすぐ）。", self.app_title),
                format!("{} {version} is ready and installs when you close it (now: the status bar or Help ▸ Restart to update).", self.app_title),
            ));
        }
        self.announced = Some(version);
    }

    fn failed(&mut self, asked: bool, why: String, cx: &mut Cx<'_>) {
        // An expired sign-in is forgotten, so Help offers signing in again.
        if self.auth.is_some() && (why.contains("expired") || why.contains("期限")) {
            if let Some(auth) = &self.auth {
                auth.sign_out();
            }
            self.signed_in = false;
        }
        self.status = Status::Failed(why.clone());
        if asked {
            cx.actions.error(why);
        }
    }

    /// Where it stands, in a few words (Settings).
    pub(crate) fn describe(&self) -> String {
        match &self.status {
            Status::Idle if self.auth.is_some() && !self.signed_in => {
                tr("ログインしていません", "Not signed in").into()
            }
            Status::Idle => tr("まだ確かめていません", "Not checked yet").into(),
            Status::SigningIn => tr(
                "ブラウザでのログインを待っています…",
                "Waiting for the browser sign-in…",
            )
            .into(),
            Status::Checking => tr("確かめています…", "Checking…").into(),
            Status::UpToDate => tr("最新です", "Up to date").into(),
            Status::Available(v) => trf(
                format!("新しい版 {v} があります"),
                format!("{v} is available"),
            ),
            Status::Downloading(v) => trf(
                format!("{v} をダウンロードしています…"),
                format!("Downloading {v}…"),
            ),
            Status::Ready(v) => trf(
                format!("{v} は閉じると入ります"),
                format!("{v} installs when the app closes"),
            ),
            Status::Installing(v) => trf(
                format!("{v} に入れ替えています…"),
                format!("Restarting as {v}…"),
            ),
            Status::Failed(why) => why.clone(),
        }
    }

    /// Kept between runs: the setting, and when it last checked.
    fn state(&self) -> serde_json::Value {
        let at = self
            .schedule
            .at
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs());
        serde_json::json!({ "auto_download": self.auto_download, "last_checked": at })
    }
}

impl Plugin for UpdatePlugin {
    fn info(&self) -> PluginInfo {
        PluginInfo {
            id: "update",
            name: tr("更新", "Updates"),
            description: tr(
                "新しい版を探して入れます。Setup か Portable の zip から入れた版で使えます。",
                "Finds and installs new versions. Works in a copy from the Setup or Portable zip.",
            ),
            default_enabled: true,
            required: false,
        }
    }

    fn commands(&self) -> Vec<CommandSpec> {
        use nolumia_desk_ui::icons;
        let mut commands = vec![
            CommandSpec::new("update.check", tr("更新の確認", "Check for updates"))
                .menu("Help")
                .icon(icons::CLOUD_ARROW_DOWN),
            CommandSpec::new(
                "update.download",
                tr("新しい版をダウンロード", "Download the new version"),
            )
            .menu("Help")
            .icon(icons::DOWNLOAD_SIMPLE),
            CommandSpec::new("update.install", tr("再起動して更新", "Restart to update"))
                .menu("Help")
                .icon(icons::ROCKET_LAUNCH)
                .on_toolbar()
                .fly_away(),
            CommandSpec::new(
                "update.notes",
                tr("新しい版の変更点…", "What's new in the new version…"),
            )
            .menu("Help"),
        ];
        if self.auth.is_some() {
            commands.push(
                CommandSpec::new(
                    "update.sign_in",
                    tr("更新のためにログイン…", "Sign in for updates…"),
                )
                .menu("Help")
                .icon(icons::SIGN_IN),
            );
            commands.push(
                CommandSpec::new(
                    "update.sign_out",
                    tr("更新のログインを解除", "Sign out of updates"),
                )
                .menu("Help")
                .icon(icons::SIGN_OUT),
            );
        }
        commands
    }

    fn applies(&self, id: &str, _cx: &mut Cx<'_>) -> bool {
        let signed_in_or_open = self.auth.is_none() || self.signed_in;
        match id {
            "update.check" => signed_in_or_open,
            "update.download" => matches!(self.status, Status::Available(_)),
            "update.install" => self.is_ready(),
            "update.notes" => self.found.as_ref().is_some_and(|f| !f.notes.is_empty()),
            "update.sign_in" => !self.signed_in,
            "update.sign_out" => self.signed_in,
            _ => true,
        }
    }

    fn can_run(&self, id: &str, _cx: &mut Cx<'_>) -> bool {
        !matches!(id, "update.check" | "update.download" | "update.sign_in") || !self.busy()
    }

    fn run_command(&mut self, id: &str, cx: &mut Cx<'_>) {
        match id {
            "update.check" if self.installed.is_none() => cx.actions.info(not_installed()),
            "update.check" => self.start_check(true),
            "update.download" => self.download_found(cx),
            "update.install" => self.restart_to_update(cx),
            // The notes are in Settings ▸ Updates.
            "update.notes" => cx.actions.push(Action::RunCommand("shell.settings".into())),
            "update.sign_in" => self.start_sign_in(),
            "update.sign_out" => self.sign_out(cx),
            _ => {}
        }
    }

    fn on_shutdown(&mut self, _docs: &mut [Box<dyn DocumentView>]) {
        if self.is_ready() {
            // Failing here costs nothing: the next start swaps it in.
            let _ = self.backend.apply_on_exit(self.restart.is_some());
        }
    }

    fn on_documents(&mut self, _docs: &mut [Box<dyn DocumentView>], actions: &mut Actions) {
        // Only what closing would stop to ask about: an Untitled tab that closing keeps is no
        // reason to wait.
        self.unsaved_tab = actions.closing_would_ask_about().map(str::to_string);
    }

    fn on_frame(&mut self, ctx: &egui::Context, cx: &mut Cx<'_>) {
        if self.ctx.is_none() {
            self.ctx = Some(ctx.clone());
        }
        // Sign-in runs on its own threads: its messages follow the app's language.
        nolumia_signin::set_english(lang() == Lang::En);
        if let Some(Restart::Flying(at)) = self.restart {
            let flown = at.elapsed();
            if flown >= FLY_AWAY {
                // Every window, not just this one; installing happens in on_shutdown.
                self.restart = Some(Restart::Closing);
                cx.actions.push(Action::Quit);
                ctx.request_repaint();
            } else {
                ctx.request_repaint_after(FLY_AWAY - flown);
            }
        }
        if let Some(rx) = &self.work {
            if let Ok(done) = rx.try_recv() {
                self.work = None;
                self.finish(done, cx);
            }
            return;
        }
        let waiting = self.is_ready() || matches!(self.status, Status::Available(_));
        if waiting || !self.can_check() {
            // One version waits at a time; the next start looks again.
        } else if next_check_due(self.schedule.started, self.schedule.last, Instant::now()) {
            self.start_check(false);
        } else if self.schedule.last.is_none() {
            // Wake up for the first check even if nothing else asks for a frame.
            ctx.request_repaint_after(FIRST_CHECK_AFTER);
        }
    }

    fn status_text(&mut self, _cx: &mut Cx<'_>) -> Option<String> {
        let app = self.app_title;
        match &self.status {
            Status::SigningIn => Some(
                tr(
                    "ブラウザでのログインを待っています…",
                    "Waiting for the browser sign-in…",
                )
                .into(),
            ),
            Status::Checking => Some(tr("更新を確かめています…", "Checking for updates…").into()),
            Status::Available(v) => Some(trf(
                format!("{app} {v} があります"),
                format!("{app} {v} is available"),
            )),
            Status::Downloading(v) => Some(trf(
                format!("{v} をダウンロード中…"),
                format!("Downloading {v}…"),
            )),
            Status::Ready(v) => Some(trf(format!("再起動で {v} に"), format!("{v} on restart"))),
            Status::Installing(v) => Some(trf(
                format!("{v} に入れ替えています…"),
                format!("Restarting as {v}…"),
            )),
            _ => None,
        }
    }

    fn status_busy(&self) -> bool {
        self.working()
    }

    fn status_command(&self) -> Option<String> {
        match self.status {
            Status::Available(_) => Some("update.download".into()),
            Status::Ready(_) => Some("update.install".into()),
            _ => None,
        }
    }

    fn has_settings(&self) -> bool {
        true
    }

    fn show_settings(&mut self, ui: &mut egui::Ui, cx: &mut Cx<'_>) {
        crate::view::settings(self, ui, cx);
    }

    fn save_state(&self) -> Option<serde_json::Value> {
        Some(self.state())
    }

    fn load_state(&mut self, state: &serde_json::Value) {
        if let Some(on) = state
            .get("auto_download")
            .and_then(serde_json::Value::as_bool)
        {
            self.auto_download = on;
        }
        if let Some(secs) = state
            .get("last_checked")
            .and_then(serde_json::Value::as_u64)
        {
            self.schedule.at = Some(UNIX_EPOCH + std::time::Duration::from_secs(secs));
        }
    }
}
