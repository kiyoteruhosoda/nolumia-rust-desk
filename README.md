# nolumia-rust-desk

The shared parts of the Nolumia desktop apps written in Rust (egui). Started from RustEdit's own
frame. MIT License.

The repository is `nolumia-rust-desk`; the crates are called `nolumia-*`.

| Crate | What it gives an app |
|---|---|
| `nolumia-desk` | The frame: tabs (drag, split windows, preview tab), menus, toolbar, command palette, status bar, Settings, plugins, Japanese and English, one running copy (a second launch opens its files as new tabs), hiding to the tray, and a headless test kit (`nolumia_desk::headless`) |
| `nolumia-desk-ui` | The look: themes, fonts, icons, widgets |
| `nolumia-tray` | The tray icon: Open / Quit, a double click opens, closing can keep the app in the tray |
| `nolumia-desk-update` | Updates ([nolumia-rust-update](https://github.com/kiyoteruhosoda/nolumia-rust-update) underneath, sign-in with [nolumia-rust-signin](https://github.com/kiyoteruhosoda/nolumia-rust-signin) when the feed wants it): Help menu, status bar, Settings ▸ Updates with release notes, checking and downloading on its own, installing on close |

Each crate has tests that run without a window. CI runs the coding rules, fmt, clippy and the tests
on Linux and Windows.

## Using it

```toml
[dependencies]
nolumia-desk = { git = "https://github.com/kiyoteruhosoda/nolumia-rust-desk", tag = "v0.1.0" }
nolumia-tray = { git = "https://github.com/kiyoteruhosoda/nolumia-rust-desk", tag = "v0.1.0" }
nolumia-desk-update = { git = "https://github.com/kiyoteruhosoda/nolumia-rust-desk", tag = "v0.1.0" }
```

Every crate of one app names **the same tag**. An app's `main` does four things: let
`nolumia_desk_update::startup` handle install and update runs, `instance::claim` (a second
launch hands its files over and ends), list the plugins, and `ShellApp::new` + `accept_requests`.

### Apps that open folders

An app whose tabs are folders (CancelCheck's git repositories) says so from its document kind:
`DocumentProvider::opens` returns `Opens::Folders(FolderWords { .. })`, with its own names for
what it opens in Japanese and English (`Words::new(ja, en)`; `FolderWords::default()` speaks of
plain folders). When every kind of an app opens folders:

- File ▸ Open (Ctrl+O) picks folders, is named in the app's words and is on the toolbar
- the first screen asks for a folder in those words, with a line saying one can be dragged in,
  and lists recent folders
- New and its "+" beside the tabs, Save, Save as, Save all and the commands that show invisible
  characters are left out; Reload is called just "Reload"

An app that opens files (RustEdit, RustLogView) keeps all of these as they were.

### Apps that open pages

An app whose tabs are pages of its own (TeamTabs' web pages) returns `Opens::Pages` from
`DocumentProvider::opens`. When every kind of an app says so, what only files and folders have
is left out: New, Open, the recent list, Save, Save as, Save all, Reload from disk (F5 and
Ctrl+O are free for the app), the commands and settings that show invisible characters, the font
settings, reopening the last tabs, the first screen's button and dropping files on the window.
The toolbar (and View ▸ Toolbar) shows only when a plugin puts a command on it
(`CommandSpec::on_toolbar`). The commands to show a side panel or a sidebar go too when no plugin offers one.
Theme, language and the plugins' own settings stay.

### Tabs in the sidebar

A plugin whose sidebar lists the tabs itself (grouped, or in a tree) says so with
`Plugin::tabs_in_sidebar`. The shell then draws no tab bar, and the sidebar is always there (no
close button, no View command to hide it). The plugin switches tabs with `Action::OpenPath` of a
tab's path, closes the one in front with the command `shell.close_tab`, and reorders them with
`Action::MoveTab` (the tab in front stays in front, and Ctrl+Tab follows the new order).

## How the library is managed

- **One repository, one version.** All crates move together and are released by a git tag
  `vMAJOR.MINOR.PATCH` on `main` (semver: a change an app must adapt to raises MAJOR, or MINOR
  while below 1.0). `Cargo.toml` versions follow the tag.
- **Sign-in and the updater are libraries of their own** (nolumia-rust-signin, nolumia-rust-update):
  they have no screen and other Rust programs use them too, so they keep their own tags.
  `nolumia-desk-update` names their tags; an app takes them through it.
- **Apps refer to a tag**, never a branch or a path, so an app builds the same way until it is
  moved on.
- **Fixes are made here, not in an app.** An app that needs the frame to change opens an issue
  (or a PR) here; the app gets it with the next tag. No app keeps a copy of a part of this library.
- **Moving apps on is Renovate's job.** Renovate reads `git` + `tag` dependencies of
  Cargo (it lists them as `nolumia-desk v0.1.0` and so on) and opens a PR in each app when a new
  tag appears; the app's CI decides whether it goes in.
- **Release notes**: each tag's GitHub release lists what changed, in words an app's owner can
  act on (what to change in the app for a MAJOR/MINOR step).

### Which app uses which version

Update this list when an app moves to a new tag (Renovate's PR in the app is the reminder).

| App | Tag |
|---|---|
| rustbase (the template) | v0.1.0 |
| RustEdit | not yet: its own copy of the frame (moving: nolumiatask #1273) |
| ArcFolder | not yet (nolumiatask #1273) |
| CancelCheck | v0.1.3 (a folder app) |
| TeamTabs | v0.1.5 (a page app, tabs in the sidebar it reorders) |

## Making a release

1. Merge to `main` with CI green.
2. Raise the version in every crate's `Cargo.toml` (and the `version` of path dependencies).
   A release that changes only documentation or CI is still a PATCH step, so apps stay in step.
3. Tag `vX.Y.Z` on that commit and push the tag; write the release notes in the GitHub release.
4. Update the table above once the apps are moved.
