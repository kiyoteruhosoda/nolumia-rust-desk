# nolumia-desk

The shared parts of the Nolumia desktop apps written in Rust (egui). Started from RustEdit's own
frame. MIT License.

| Crate | What it gives an app |
|---|---|
| `nolumia-desk` | The frame: tabs (drag, split windows, preview tab), menus, toolbar, command palette, status bar, Settings, plugins, Japanese and English, one running copy (a second launch opens its files as new tabs), hiding to the tray, and a headless test kit (`nolumia_desk::headless`) |
| `nolumia-desk-ui` | The look: themes, fonts, icons, widgets |
| `nolumia-tray` | The tray icon: Open / Quit, a double click opens, closing can keep the app in the tray |
| `nolumia-signin` | Sign-in with assay (OIDC, PKCE, a loopback port); the token kept in the Windows Credential Manager |
| `nolumia-desk-update` | Updates (nolumia-update underneath): Help menu, status bar, Settings ▸ Updates with release notes, checking and downloading on its own, installing on close |

Each crate has tests that run without a window. CI runs the coding rules, fmt, clippy and the tests
on Linux and Windows.

## Using it

```toml
[dependencies]
nolumia-desk = { git = "https://github.com/kiyoteruhosoda/nolumia-desk", tag = "v0.1.0" }
nolumia-tray = { git = "https://github.com/kiyoteruhosoda/nolumia-desk", tag = "v0.1.0" }
nolumia-desk-update = { git = "https://github.com/kiyoteruhosoda/nolumia-desk", tag = "v0.1.0" }
```

Every crate of one app names **the same tag**. The template
[rustbase](https://git.nolumia.com/kyon/rustbase) shows the whole of `main`: one running copy,
the tray, updates, and a document type of its own.

## How the library is managed

- **One repository, one version.** All crates move together and are released by a git tag
  `vMAJOR.MINOR.PATCH` on `main` (semver: a change an app must adapt to raises MAJOR, or MINOR
  while below 1.0). `Cargo.toml` versions follow the tag.
- **Apps refer to a tag**, never a branch or a path, so an app builds the same way until it is
  moved on.
- **Fixes are made here, not in an app.** An app that needs the frame to change opens an issue
  (or a PR) here; the app gets it with the next tag. No app keeps a copy of a part of this library.
- **Moving apps on is Renovate's job.** forge's Renovate reads `git` + `tag` dependencies of
  Cargo and opens a PR in each app when a new tag appears; the app's CI decides whether it goes in.
- **Release notes**: each tag's GitHub release lists what changed, in words an app's owner can
  act on (what to change in the app for a MAJOR/MINOR step).

### Which app uses which version

Update this list when an app moves to a new tag (Renovate's PR in the app is the reminder).

| App | Tag |
|---|---|
| rustbase (template) | v0.1.0 |
| RustEdit | not yet: its own copy of the frame (moving: nolumiatask #1273) |
| ArcFolder | not yet (nolumiatask #1273) |
| CancelCheck | not yet (nolumiatask #1273) |

## Making a release

1. Merge to `main` with CI green.
2. Raise the version in every crate's `Cargo.toml` (and the `version` of path dependencies).
3. Tag `vX.Y.Z` on that commit and push the tag; write the release notes in the GitHub release.
4. Update the table above once the apps are moved.
