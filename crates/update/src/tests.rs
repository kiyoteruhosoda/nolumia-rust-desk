//! The plugin with a fake feed and a fake sign-in: what it does at each step, what the status bar
//! and the Help menu say, and what it keeps between runs.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use nolumia_desk::i18n::{Lang, set_lang};
use nolumia_desk::{Action, Actions, Cx, Plugin};
use nolumia_signin::Auth;

use super::*;

#[derive(Default)]
struct FakeFeed {
    installed: Option<String>,
    /// What the feed offers.
    offers: Mutex<Option<Found>>,
    fails: Mutex<Option<String>>,
    downloads: AtomicUsize,
    applied: Mutex<Vec<bool>>,
    tokens: Mutex<Vec<Option<String>>>,
}

impl FakeFeed {
    fn installed(version: &str) -> Arc<FakeFeed> {
        Arc::new(FakeFeed {
            installed: Some(version.into()),
            ..FakeFeed::default()
        })
    }

    fn offer(&self, version: &str, notes: &str) {
        *self.offers.lock().unwrap() = Some(Found::sample(version, notes));
    }
}

impl Backend for FakeFeed {
    fn installed_version(&self) -> Option<String> {
        self.installed.clone()
    }
    fn check(&self, token: Option<&str>) -> Result<Option<Found>, String> {
        self.tokens.lock().unwrap().push(token.map(str::to_string));
        if let Some(why) = self.fails.lock().unwrap().clone() {
            return Err(why);
        }
        Ok(self.offers.lock().unwrap().clone())
    }
    fn download(&self, _found: &Found, _token: Option<&str>) -> Result<(), String> {
        self.downloads.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
    fn apply_on_exit(&self, restart: bool) -> Result<(), String> {
        self.applied.lock().unwrap().push(restart);
        Ok(())
    }
}

struct FakeAuth {
    signed_in: AtomicBool,
}

impl FakeAuth {
    fn new(signed_in: bool) -> Arc<FakeAuth> {
        Arc::new(FakeAuth {
            signed_in: AtomicBool::new(signed_in),
        })
    }
}

impl Auth for FakeAuth {
    fn is_signed_in(&self) -> bool {
        self.signed_in.load(Ordering::SeqCst)
    }
    fn sign_in(&self) -> Result<(), String> {
        self.signed_in.store(true, Ordering::SeqCst);
        Ok(())
    }
    fn sign_out(&self) {
        self.signed_in.store(false, Ordering::SeqCst);
    }
    fn access_token(&self) -> Result<String, String> {
        if self.is_signed_in() {
            Ok("token".into())
        } else {
            Err("Not signed in".into())
        }
    }
}

fn open_feed(feed: &Arc<FakeFeed>) -> UpdatePlugin {
    UpdatePlugin::with("Sample", feed.clone(), None)
}

/// Frames until the work under way is done; returns what it said.
fn settle(plugin: &mut UpdatePlugin, actions: &mut Actions) -> Vec<String> {
    let ctx = egui::Context::default();
    let until = Instant::now() + Duration::from_secs(5);
    plugin.on_frame(&ctx, &mut Cx::new(actions, None));
    while plugin.busy() {
        assert!(Instant::now() < until, "the work did not finish");
        std::thread::sleep(Duration::from_millis(5));
        plugin.on_frame(&ctx, &mut Cx::new(actions, None));
    }
    actions.drain_for_test()
}

fn run(plugin: &mut UpdatePlugin, id: &str, actions: &mut Actions) {
    plugin.run_command(id, &mut Cx::new(actions, None));
}

fn applies(plugin: &UpdatePlugin, id: &str) -> bool {
    let mut actions = Actions::default();
    plugin.applies(id, &mut Cx::new(&mut actions, None))
}

#[test]
fn the_first_check_waits_a_minute_then_every_six_hours() {
    let t0 = Instant::now();
    assert!(!next_check_due(t0, None, t0 + Duration::from_secs(59)));
    assert!(next_check_due(t0, None, t0 + FIRST_CHECK_AFTER));
    let last = t0 + FIRST_CHECK_AFTER;
    assert!(!next_check_due(
        t0,
        Some(last),
        last + Duration::from_secs(5 * 3600)
    ));
    assert!(next_check_due(t0, Some(last), last + CHECK_EVERY));
}

#[test]
fn a_copy_built_by_hand_says_why_it_cannot_update() {
    set_lang(Lang::En);
    let feed = Arc::new(FakeFeed::default());
    let mut plugin = open_feed(&feed);
    let mut actions = Actions::default();
    run(&mut plugin, "update.check", &mut actions);
    let said = actions.drain_for_test().join("\n");
    assert!(said.contains("Setup or Portable"), "{said}");
    assert_eq!(plugin.status(), &Status::Idle);
}

#[test]
fn an_automatic_check_downloads_quietly_and_waits_for_closing() {
    set_lang(Lang::En);
    let feed = FakeFeed::installed("1.0.0");
    feed.offer("1.0.1", "- Faster");
    let mut plugin = open_feed(&feed);
    plugin.schedule.started = Instant::now() - FIRST_CHECK_AFTER * 2;
    let mut actions = Actions::default();
    let said = settle(&mut plugin, &mut actions);
    // Checked, then downloading...
    settle(&mut plugin, &mut actions);
    assert_eq!(plugin.status(), &Status::Ready("1.0.1".into()));
    assert_eq!(feed.downloads.load(Ordering::SeqCst), 1);
    // ...and said so once, when it was ready.
    let said = [said, actions.drain_for_test()].concat().join("\n");
    assert!(!said.contains("Downloading"), "{said}");
    assert_eq!(
        plugin
            .status_text(&mut Cx::new(&mut actions, None))
            .as_deref(),
        Some("1.0.1 on restart")
    );
    assert_eq!(plugin.status_command().as_deref(), Some("update.install"));
    assert!(applies(&plugin, "update.install"));

    plugin.on_shutdown(&mut []);
    assert_eq!(*feed.applied.lock().unwrap(), [false]);
}

#[test]
fn with_downloading_off_it_waits_for_the_user_then_downloads() {
    set_lang(Lang::En);
    let feed = FakeFeed::installed("1.0.0");
    feed.offer("1.0.1", "");
    let mut plugin = open_feed(&feed);
    plugin.auto_download = false;
    let mut actions = Actions::default();
    run(&mut plugin, "update.check", &mut actions);
    let said = settle(&mut plugin, &mut actions).join("\n");
    assert_eq!(plugin.status(), &Status::Available("1.0.1".into()));
    assert!(said.contains("1.0.1 is available"), "{said}");
    assert_eq!(feed.downloads.load(Ordering::SeqCst), 0);
    assert_eq!(plugin.status_command().as_deref(), Some("update.download"));
    assert!(applies(&plugin, "update.download"));

    run(&mut plugin, "update.download", &mut actions);
    settle(&mut plugin, &mut actions);
    assert_eq!(plugin.status(), &Status::Ready("1.0.1".into()));
    assert_eq!(feed.downloads.load(Ordering::SeqCst), 1);
}

#[test]
fn up_to_date_is_said_only_when_asked() {
    set_lang(Lang::Ja);
    let feed = FakeFeed::installed("1.0.0");
    let mut plugin = open_feed(&feed);
    let mut actions = Actions::default();
    run(&mut plugin, "update.check", &mut actions);
    let said = settle(&mut plugin, &mut actions).join("\n");
    assert_eq!(said, "Sample は最新です。");
    assert_eq!(plugin.status(), &Status::UpToDate);
    set_lang(Lang::En);
}

#[test]
fn the_release_notes_come_with_the_new_version() {
    set_lang(Lang::En);
    let feed = FakeFeed::installed("1.0.0");
    feed.offer("1.0.1", "- 検索が速くなりました\n- Faster search");
    let mut plugin = open_feed(&feed);
    assert!(!applies(&plugin, "update.notes"));
    let mut actions = Actions::default();
    run(&mut plugin, "update.check", &mut actions);
    settle(&mut plugin, &mut actions);
    settle(&mut plugin, &mut actions);
    assert_eq!(
        plugin.found().unwrap().notes,
        "- 検索が速くなりました\n- Faster search"
    );
    assert!(applies(&plugin, "update.notes"));
    // They show in Settings ▸ Updates.
    run(&mut plugin, "update.notes", &mut actions);
    let asked = actions.drain_actions_for_test();
    assert!(matches!(&asked[..], [Action::RunCommand(id)] if id == "shell.settings"));
}

#[test]
fn restarting_to_update_waits_only_for_what_closing_would_ask_about() {
    set_lang(Lang::En);
    let feed = FakeFeed::installed("1.0.0");
    feed.offer("1.0.1", "");
    let mut plugin = open_feed(&feed);
    let mut actions = Actions::default();
    run(&mut plugin, "update.check", &mut actions);
    settle(&mut plugin, &mut actions);
    settle(&mut plugin, &mut actions);

    actions.set_closing_would_ask(Some("notes.txt".into()));
    plugin.on_documents(&mut [], &mut actions);
    run(&mut plugin, "update.install", &mut actions);
    let said = actions.drain_for_test().join("\n");
    assert!(said.contains("Save or close \"notes.txt\""), "{said}");

    actions.set_closing_would_ask(None);
    plugin.on_documents(&mut [], &mut actions);
    run(&mut plugin, "update.install", &mut actions);
    assert_eq!(plugin.status(), &Status::Installing("1.0.1".into()));
    assert!(plugin.status_busy());
    // The app closes once the rocket has flown out of its button (and the status bar has
    // shown it); once only.
    assert!(actions.drain_actions_for_test().is_empty());
    let ctx = egui::Context::default();
    plugin.on_frame(&ctx, &mut Cx::new(&mut actions, None));
    assert!(
        actions.drain_actions_for_test().is_empty(),
        "not while the rocket flies"
    );
    plugin.restart = Some(crate::plugin::Restart::Flying(
        std::time::Instant::now() - nolumia_desk::FLY_AWAY,
    ));
    plugin.on_frame(&ctx, &mut Cx::new(&mut actions, None));
    let quits = actions.drain_actions_for_test();
    assert_eq!(
        quits.iter().filter(|a| matches!(a, Action::Quit)).count(),
        1
    );
    plugin.on_frame(&ctx, &mut Cx::new(&mut actions, None));
    assert!(actions.drain_actions_for_test().is_empty());
    plugin.on_shutdown(&mut []);
    assert_eq!(*feed.applied.lock().unwrap(), [true]);
}

#[test]
fn a_feed_for_signed_in_users_offers_sign_in_first_and_sends_the_token() {
    set_lang(Lang::En);
    let feed = FakeFeed::installed("1.0.0");
    let auth = FakeAuth::new(false);
    let mut plugin = UpdatePlugin::with("Sample", feed.clone(), Some(auth.clone()));
    assert!(applies(&plugin, "update.sign_in"));
    assert!(!applies(&plugin, "update.sign_out"));
    assert!(!applies(&plugin, "update.check"));
    // No automatic check while signed out.
    plugin.schedule.started = Instant::now() - FIRST_CHECK_AFTER * 2;
    let mut actions = Actions::default();
    settle(&mut plugin, &mut actions);
    assert!(feed.tokens.lock().unwrap().is_empty());

    run(&mut plugin, "update.sign_in", &mut actions);
    let said = settle(&mut plugin, &mut actions).join("\n");
    assert!(said.contains("Signed in"), "{said}");
    // Signing in checks right away, with the token.
    settle(&mut plugin, &mut actions);
    assert_eq!(*feed.tokens.lock().unwrap(), [Some("token".to_string())]);
    assert!(applies(&plugin, "update.sign_out"));

    run(&mut plugin, "update.sign_out", &mut actions);
    assert!(!auth.is_signed_in());
    assert!(applies(&plugin, "update.sign_in"));
}

#[test]
fn an_expired_sign_in_is_forgotten() {
    set_lang(Lang::En);
    let feed = FakeFeed::installed("1.0.0");
    *feed.fails.lock().unwrap() = Some("The sign-in has expired. Sign in again.".into());
    let auth = FakeAuth::new(true);
    let mut plugin = UpdatePlugin::with("Sample", feed.clone(), Some(auth.clone()));
    let mut actions = Actions::default();
    run(&mut plugin, "update.check", &mut actions);
    let said = settle(&mut plugin, &mut actions).join("\n");
    assert!(said.contains("expired"), "{said}");
    assert!(!auth.is_signed_in());
    assert!(applies(&plugin, "update.sign_in"));
}

#[test]
fn the_setting_and_the_last_check_are_kept_between_runs() {
    let feed = FakeFeed::installed("1.0.0");
    let mut plugin = open_feed(&feed);
    plugin.auto_download = false;
    let mut actions = Actions::default();
    run(&mut plugin, "update.check", &mut actions);
    settle(&mut plugin, &mut actions);
    let state = plugin.save_state().unwrap();
    assert_eq!(state["auto_download"], serde_json::json!(false));
    assert!(state["last_checked"].as_u64().is_some());

    let mut next = open_feed(&feed);
    next.load_state(&state);
    assert!(!next.auto_download);
    assert!(next.schedule.at.is_some());
}

#[test]
fn how_long_ago_in_both_languages() {
    set_lang(Lang::Ja);
    assert_eq!(ago(5), "たった今");
    assert_eq!(ago(180), "3 分前");
    assert_eq!(ago(7200), "2 時間前");
    set_lang(Lang::En);
    assert_eq!(ago(60), "1 minute ago");
    assert_eq!(ago(3 * 86_400), "3 days ago");
}

#[test]
fn the_help_menu_and_the_status_bar_in_the_whole_frame() {
    use nolumia_desk::ShellConfig;
    use nolumia_desk::headless::Headless;
    use nolumia_desk::i18n::LanguageChoice;
    use nolumia_desk::settings::Settings;

    let dir = tempfile::tempdir().unwrap();
    let feed = FakeFeed::installed("1.0.0");
    feed.offer("1.0.1", "");
    let plugin = UpdatePlugin::with("Sample", feed.clone(), None);
    let mut shell = Headless::new(ShellConfig {
        app_name: "Sample",
        version: "1.0.0",
        plugins: vec![Box::new(plugin)],
        open_paths: Vec::new(),
        initial_settings: Some(Settings {
            language: LanguageChoice::Ja,
            ..Settings::default()
        }),
        settings_path: Some(dir.path().join("shell.json")),
    });
    let help = shell
        .menus()
        .into_iter()
        .find(|m| m.title == "ヘルプ")
        .unwrap();
    assert_eq!(help.items, ["更新の確認"]);

    shell.app.run_command("update.check", &shell.ctx.clone());
    let until = Instant::now() + Duration::from_secs(5);
    while !shell.status_texts().iter().any(|t| t.contains("再起動")) {
        assert!(Instant::now() < until, "{:?}", shell.status_texts());
        std::thread::sleep(Duration::from_millis(5));
        shell.frame();
    }
    assert_eq!(shell.status_texts(), ["再起動で 1.0.1 に"]);
    let help = shell
        .menus()
        .into_iter()
        .find(|m| m.title == "ヘルプ")
        .unwrap();
    assert!(
        help.items.contains(&"再起動して更新".to_string()),
        "{help:?}"
    );
    set_lang(Lang::En);
}
