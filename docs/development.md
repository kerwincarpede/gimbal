# Developing Nimble

Nimble is built with Rust and [Tauri 2](https://tauri.app/), with a React + TypeScript frontend. This page covers building it from source and running the checks.

## Layout

| Path | Contents |
| --- | --- |
| `package.json` | npm workspace root over `src/*`; holds the one lockfile |
| `src/nimble/` | The Tauri project |
| `src/nimble/src/` | Frontend: React + TypeScript + Vite. `app/` holds what the window shares, such as the typed commands in `api.ts` |
| `src/nimble/src-tauri/` | Backend: Rust |
| `src/nimble/src-tauri/icons/` | App icons, generated from the SVGs in `icons/source/` (see the README there) |
| `src/nimble-docs/` | The docs site: [Starlight](https://starlight.astro.build/), published at <https://kerwincarpede.github.io/nimble/>, with the one-line installer in `public/install.sh` |
| `AGENTS.md` | The rules every change follows, and which standard to read for which task |
| `docs/standards/` | The Rust, frontend, design, writing and PR standards |

## Prerequisites

1. Install [Node.js 22.23.4 or a newer LTS release](https://nodejs.org/) and the stable Rust toolchain via [rustup](https://rustup.rs/), with `rustup component add rustfmt clippy`.
2. Install the Tauri system dependencies for your OS, see [Tauri prerequisites](https://tauri.app/start/prerequisites/). On Debian/Ubuntu:

   ```sh
   sudo apt-get install -y libwebkit2gtk-4.1-dev libayatana-appindicator3-dev \
     librsvg2-dev libxdo-dev libssl-dev patchelf build-essential curl wget file
   ```

3. Install the frontend dependencies from the repository root, which is an npm workspace over `src/*`:

   ```sh
   npm ci
   ```

## Run

```sh
cd src/nimble
npm run tauri dev
```

This starts Vite on port 1420 and opens the Nimble window. Frontend changes reload at once; Rust changes rebuild and restart the app.

The window shows **Workspaces**, **Benches**, **Leader Cuts** and **Focus**, with **Settings** in a dialog. The welcome dialog opens on any computer that has not finished or skipped it, even when the configuration folder already has files (a folder linked from dotfiles is not new, and macOS still needs its permissions). Finishing or skipping it is remembered in the webview's local storage (`nimble.setupDismissed`), apart from the configuration. When it opens, it notes whether a leader and a Bench already exist and leaves out those steps. Windows and X11 have no permissions step. To try first-run setup without touching your own configuration, run with `HOME` (or `USERPROFILE` on Windows) pointing at an empty folder: the configuration folder is always `~/.config/nimble` and ignores `XDG_CONFIG_HOME`. On Linux, also point `XDG_CONFIG_HOME` and `XDG_DATA_HOME` at empty folders for that run; they give the webview fresh storage. The frontend tests fake the backend with `mockCommands`, so no test needs the Rust side running.

### Fake updates

To see the **Updates** dialog without a newer release, set `NIMBLE_FAKE_UPDATE` in a debug build. `1` offers version 99.0.0 with a sample of what it brings; any other value is the version offered:

```sh
NIMBLE_FAKE_UPDATE=1 npm run tauri dev
```

Choosing **Install and restart** on a fake update pretends to download for about four seconds, so the progress bar can be seen, then closes the dialog. It downloads nothing and does not restart. Release builds ignore the variable.

To build an installer for your platform:

```sh
cd src/nimble
npm run tauri build
```

### Workspace hiding QA on macOS

Use a disposable macOS session and get consent before changing Accessibility access, pausing another manager, moving windows or capturing evidence. Save the prior settings so you can restore them after the trial.

Build a release copy with `npm run tauri build` from `src/nimble`, quit any other window manager, enable management. Check `nimble status` before switching. Compare actual frames before and after each move, along with the frames and states of windows the switch should leave alone. Recover windows using **Bring all windows back** or `nimble bring-all-back` before restoring your prior setup. Record results and any omitted conditions in [macOS Workspace recovery](desk-recovery.md).

## Shared runtime and feature ownership

Leader menus and Bench recipes share one runtime, so its contracts change only together with their TypeScript mirrors.

| Contract | Rust | TypeScript |
| --- | --- | --- |
| Actions: a target per platform (`unavailable`, app, folder, URL, command) | `src-tauri/src/runtime/action.rs` | `src/runtime/types.ts` |
| Configuration store: `leaders.toml`, `benches.toml`, `tiling.toml` and `settings.toml` in `~/.config/nimble`, read by namespace per feature | `src-tauri/src/runtime/config.rs`, `leaders_file.rs`, `schemas.rs` | `ConfigSnapshot`, `ConfigFile` and `TextError` in `src/runtime/types.ts` |
| Executor: runs stored actions off the main thread | `src-tauri/src/runtime/executor.rs` | `RunOutcome` |
| Target fields and app picker | | `src/runtime/TargetFields.tsx` |
| Shared controls: dialog, segmented control, switch, fader, toasts, icons, key labels | | `src/app/` |

- **Actions.** App targets use a macOS bundle ID, a Windows executable path or AUMID, or a Linux desktop-entry ID. URLs are kept byte for byte, so `raycast://` deeplinks keep their encoded arguments; handing a URL over does not mean its target finished. Commands are an argument list or a shell script, with a working folder, environment, timeout (up to 1 hour) and output limit (up to 1 MiB). On macOS and Linux a command's PATH is the inherited one followed by the usual tool folders (Homebrew, `~/.local/bin`, `~/.cargo/bin`, Nix, Snap), because an app opened from the Dock or a launcher gets only the system folders; a PATH in the command's environment replaces it (`runtime::executor::command_search_path`).
- **Configuration.** The folder defaults to `~/.config/nimble` on every system (`%USERPROFILE%\.config\nimble` on Windows), ignoring `XDG_CONFIG_HOME`; a folder chosen in Settings overrides it and is remembered in `config-location.json` in the app's config folder. A symlinked folder or file is kept as given, never resolved or created, so it can be linked from a dotfiles repository; atomic saves write through a linked file so it stays a link. Each namespace lives in one file (`FILES` in `config.rs`): `leader` in `leaders.toml` (flat chords, see `leaders_file.rs`; `url`, `run`, `app` and `folder` short forms and omitted action IDs are expanded on read and kept as written on save), `workspace` in `benches.toml` (or the existing `workspaces.toml`), `tiling` at the top of `tiling.toml` with `desks` under `[workspaces]` (or `[desks]`), and `settings` in `settings.toml`. `ConfigStore::peek_namespace` reads only the file holding a namespace, so the manager's once-a-second tiling and Workspace polls keep working while another file is broken. New files start with a `#:schema` line and `version = 1`; `schemas.rs` derives the schemas with `schemars` from the model types and writes them into `schemas/` in the local data folder at start, only when they changed, so the configuration folder holds only the user's files and the installed version owns the schemas. The `#:schema` line is a `file://` URL of the schema there (stable across updates and moves, unlike the install folder, which is read-only on macOS and Linux packages). At start, a file whose first line is still the `#:schema ./<name>.schema.json` earlier releases wrote is pointed at the new location; linked files and lines the user changed are left alone. `check_text` checks a file's syntax, version and whether its feature can read it before Nimble creates a file. Saves are diffed onto the file's `toml_edit` document, so comments, order and layout survive; Bench entries are matched by ID and display setups by platform and display set, and unset values are omitted. Saves are atomic and serialised. The configuration's revision lists each file's revision including both Bench filenames, and a save is a conflict only when its own file changed outside Nimble. Each file keeps its last clean copy as `<name>.last-good.toml` in `last-good/<hash of the configuration folder>/` in the local data folder (beside the file only for a store with no local folder, as in tests), so the configuration folder holds only the user's files; it is opened when the file is broken; until the file is fixed, every save to it is refused (`ConfigError::Broken`, naming its first problem's line and column) rather than written over it. Export writes every file into one zip; **Import…** takes a zip and **Import folder…** a folder, replacing every file as written; **Change…** adopts a folder's files and copies only the missing ones. `runtime::watch` watches the folder (not the files, since saves replace them by rename), matching as-given (inotify) or resolved (FSEvents) paths, ignores Nimble's own saves by revision, and emits `runtime://config-changed` with `{ revision, file }`; import and a new folder emit it with only `revision`, and the leader binds its leaders' keys again on it. The main window also checks the revision when it regains focus, for folders where notifications are missed. Nimble has no editor of its own: `code_editor.rs` opens a file (`openFile`, which first creates a missing one) or the folder (`openFolderInVsCode`) in Visual Studio Code, found in `/Applications` on macOS, `Programs` and `Program Files` on Windows, and `PATH` or the usual package, Snap and Flatpak places on Linux; the `vscode` request tells Settings whether it is installed. A file falls back to the system text editor (`open -t`, Notepad, `xdg-open`) when VS Code isn't found or won't start. To keep the folder in a dotfiles repository, link `~/.config/nimble` to it; there is nothing to ignore.
- **Workspace edits.** The editor (`manager/editor.rs`) checks the revision of each configuration file an edit touches, and a rename can also replace the hidden-window journal. Before the first replacement, `ConfigStore::edit_workspaces` checks that every file and its folder can be written, then records each file's old and new bytes in `workspace-edit.json` in the app's local data folder, beside `desk-recovery.json` and never in the shared configuration folder. An edit that fails part-way is undone at once. Startup settles an edit a crash interrupted before the manager opens the journal: it finishes it, undoes it when a file cannot be written, and discards it when nothing was written. A file changed outside Nimble since keeps that change while the rest is undone, and the Workspaces page explains what happened. While the app runs, any read settles a leftover edit by undoing it, so only a folder that cannot be written keeps Workspace commands waiting; recovering parked windows never waits. New and renamed Workspaces need names that differ in more than case, though files with such names still load. A configuration from an earlier release with no Workspace list gets the seven Workspaces that release implied, written to `tiling.toml`; until that write succeeds they are used from memory. `named-workspaces-v1.json` in the local data folder remembers which folders were brand new on this computer, so those start empty. The editor tests use temporary files, injected write faults (`config::fail_durable_writes`) and fake desktop data.
- **Settings.** `runtime::settings` reads and saves each of Nimble's own settings in `settings.toml`; a missing one is the feature's default. The theme (`theme`), text size (`textScale`), update channel (`updateChannel`), leader menu look (`menu`), Hyper choice (`hyper`), Start at login (`startAtLogin`), Leader Cuts autosave (`autosave`), focus highlight (`highlight`), AI usage providers, check interval and display (`aiUsage.providers`, `aiUsage.intervalMinutes`, `aiUsage.display`), keyboard (`keyboard`) and Workspace displays (`workspaceDisplays`) live there. Earlier releases kept per-computer overrides in `computers.toml`; `settings::absorb_computers` copies this computer's table (named in `computer.json` beside `config-location.json`, or its host name) into `settings.toml` once for each folder, recorded in `computers-merged-v1.json` in the local data folder, with its values winning, and leaves `computers.toml` unread. A broken file falls back to its last good copy, so a typo never resets the settings; saves change the file as it is on disk under the store's write lock (`ConfigStore::modify_namespace`) and refuse a broken file instead of overwriting it. `settings.toml` is typed (`SharedSettings`), so its schema and `check_text` catch a wrong value. Any change to `settings.toml`, whether an outside edit, an import or a new folder, re-applies the settings (the theme too, sent to every window as `appearance://theme`); the page reads them through `src/runtime/settingStore.ts`. The Hyper crash state stays in the app data folder.
- **AI usage.** On macOS, `bar::ai_usage` shares one in-memory reading and schedule per provider across displays. The scheduler uses a monotonic clock for intervals and the panel's 60-second cooldown; views use Unix time to show reset times, pace and age. Only providers in `aiUsage.providers` are checked. Provider adapters run off the main thread, using HTTPS without redirects for Claude and Copilot and bounded subprocesses for local tools. Errors are shown without the provider's raw response. See [AI usage](ai-usage.md) for the endpoints and login requirements.
- **Commands.** The executor runs any command stored in the configuration, only when the user launches its Bench or presses its key; the page names the stored action, never a command string. Earlier versions kept a `trusted-commands.json` list in the app data folder; `RuntimeState::open` deletes it.
- **Requests.** The page calls three commands, registered once in `lib.rs`: `runtime_request`, `leader_request` and `workspace_request`. Each takes a `request` tagged by `kind`. A feature adds an operation as a variant of its own request enum (`RuntimeRequest`, `LeaderRequest`, `WorkspaceRequest`) and its TypeScript mirror and result map in its `api.ts`; `src/test/mockCommands.ts` picks them up without changes.
- **Ownership.** `src/runtime/` and `src-tauri/src/runtime/` are shared. `src/leader/`, `src-tauri/src/leader/` and the `leader` namespace belong to the leader track; `src/workspace/`, `src-tauri/src/workspace/` and the `workspace` namespace to the Bench track. A new namespace is added to `NAMESPACES` in `config.rs`.
- **Leaders.** The `leader` namespace holds `{ leaders: [{ id, name, description?, trigger: { key, mode, holdMs }, helpMode, helpDelayMs, items }] }` (`leader::model::LeaderConfig`). `read_config` migrates the older shape (one menu plus triggers) on read, deterministically, so leader IDs stay stable until the next save; only `saveConfig` writes the new shape. The page reads the migrated configuration with the `load` request and never parses the namespace itself. Each ordinary leader with a key becomes one binding, a `LeaderTrigger` whose path is the leader's ID. A leader with `trigger.mode: "hyper"` is the **Hyper shortcuts** group: each top-level item becomes a shortcut binding with path `[leader ID, item key]`, using this computer's **Include Shift** setting. A leaf runs through the shared executor without opening the overlay; a submenu opens there for the next key. These bindings are checked for clashes under both modifier sets and rebound when **Include Shift** changes. The overlay's `leader://activate` payload is `{ leader, revision, path }`, and `run` names the leader by ID.
- **Leader input.** Each leader's key is a global shortcut (the global-shortcut plugin) or, for Tap and Hold, a native capture: a Quartz event tap on macOS, a low-level keyboard hook on Windows, and passive grabs on X11 (`leader::input`). The overlay window then takes the keys and closes when it loses focus. On Wayland the shortcuts are also bound through the GlobalShortcuts portal (`leader::portal`), in a new session each time they change; where that fails, a desktop shortcut running `nimble --leader` opens the first leader through the single-instance plugin. `leader::input::InputGate` is the synchronous pass, consume or replay decision the native hooks call, and it releases every key it swallowed when a menu is cancelled or Nimble quits.
- **Bench keys.** A `workspace` menu item stores a Bench ID and a mode. `leader_request` `run` finds the leader by ID and the item with `model::find_leaf`, then calls `workspace::run_saved`, which resolves the ID in the current configuration and uses the same reservation and worker as the page's `activate` and `restore` requests. Starts and ends emit `workspace://activation`, which the Benches page listens for so it follows runs it did not start; `Activation::shortfall` summarises a partial result for the overlay.
- **Capture and health.** `openWindows` finds running installed apps and lists their windows through the same `WindowAccess::windows` lookup a restore uses, so every captured window can be found again; `apps` and `checkApps` read installed apps (Launch Services and `/Applications` on macOS, the shell Apps folder on Windows, desktop entries on Linux).
- **Activity.** `workspace::activity` records each launch and rearrange when it ends, from the page or a leader, and keeps the last five per Bench in `activity.json` in the app data folder. It is never written to the configuration folder.
- **Background.** Closing the main window hides it. The tray or menu-bar icon offers **Open Nimble** and **Quit Nimble**; without a tray, launching Nimble again (the single-instance plugin) or clicking the Dock icon reopens it. On Linux, Settings counts a tray as present only when a StatusNotifierWatcher is on the session bus or an XEmbed system tray is running, since the icon is created either way. **Start at login** uses the autostart plugin and is off by default. On macOS, it passes a launch marker in Nimble’s existing LaunchAgent. Nimble adds the marker to enabled items in place when it starts. Only the first instance reads it and verifies that launchd lists its PID for the login job; update restarts cannot reuse the marker. Every other launch on macOS requests placement after Workspace recovery; a login launch also needs **Resume window management at login**. Its opt-in is a boolean in `resume-window-management-at-login.json` in the app data folder, off when missing or unreadable. It does not use computer names, `settings.toml` or `computers.toml`, and is not imported or exported with configuration.

### Dependencies

| Dependency | Why |
| --- | --- |
| `tauri` features `tray-icon`, `image-png` | The tray or menu-bar icon |
| `tauri-plugin-dialog`, XDG portal backend | Folder and file pickers for the configuration folder, import and export. On Linux the pickers come from the desktop portal (`xdg-desktop-portal`), which GNOME and KDE provide |
| `tauri-plugin-global-shortcut` | The root leader shortcut |
| `tauri-plugin-autostart` | Opt-in **Start at login** |
| `tauri-plugin-single-instance` | A second launch reopens the running copy |
| `notify-debouncer-mini` | Watches the configuration folder |
| `core-graphics` (macOS), `windows` (Windows), `x11rb` with `xtest` (Linux) | Native key interception backends; each reuses a version tauri already locks |
| `objc2-app-kit` `NSWorkspace` and `objc2-foundation` `NSBundle` (macOS), `windows` `Win32_UI_Shell`, `Win32_System_Com` and `Win32_Storage_EnhancedStorage` (Windows), `gio` (Linux) | The installed apps a workspace item can open, read from app bundles, the shell's Apps folder and desktop entries; features of crates already locked |
| `ashpd` 0.13 and `futures-util` (Linux) | The Wayland GlobalShortcuts portal; 0.13 reuses tauri's zbus 5 |
| `tempfile` (dev) | Temporary folders for the configuration tests |

All are called from Rust, so the page needs no plugin permissions; the overlay window has its own capability, `capabilities/overlay.json`. On Linux the tray needs `libayatana-appindicator3`, already in the prerequisites above.

## Checks

Run these before you push. CI runs the same checks. From the repository root, install dependencies and test the CI scripts.

```sh
npm ci
python3 -m unittest discover .github/scripts
```

From `src/nimble/`, run `npm run verify:frontend` before pushing. It runs lint and the production build concurrently and reports failure if either fails. Also run the coverage and Rust checks below.

| Command | What it checks |
| --- | --- |
| `npm run verify:frontend` | ESLint, TypeScript checks and the production bundle |
| `npm run test` | The Vitest tests |
| `npm run test:coverage` | The Vitest tests, failing below 90% of lines or 83% of branches |
| `cargo fmt --manifest-path src-tauri/Cargo.toml --check` | Rust formatting |
| `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings` | Rust lints, with warnings as errors |
| `cargo test --manifest-path src-tauri/Cargo.toml` | The Rust tests |

The coverage report is written to `src/nimble/coverage/`.

CI runs the Rust tests under `cargo llvm-cov` instead of `cargo test`. To measure Rust coverage locally, install [cargo-llvm-cov](https://github.com/taiki-e/cargo-llvm-cov) and the `llvm-tools-preview` rustup component, then run:

```sh
cargo llvm-cov --manifest-path src-tauri/Cargo.toml --summary-only
```

On Windows, Tauri embeds the Common Controls 6 manifest only in the app, so the test executables would fail to start. `build.rs` turns that off and has the linker embed `windows-app-manifest.xml`, the same manifest, in every binary instead.

## CI

[`.github/workflows/ci.yml`](../.github/workflows/ci.yml) runs on every pull request except those that change only the docs site in `src/nimble-docs/`, `docs/` or Markdown, and never publishes anything. Release builds call it through `workflow_call` with a `version` and a draft `release_id` (see [Releases](#releases)); those builds are main's CI.

| Job | Runs on | What it does |
| --- | --- | --- |
| Checks | Ubuntu 24.04 | `npm run lint`, the CI script tests, `npm run test:coverage`, `npm run build`, `cargo fmt --check`, `cargo clippy` with warnings as errors, and the Rust tests under `cargo llvm-cov` |
| Rust tests | Windows | `cargo test`, so code behind `#[cfg(windows)]` is tested as well as built |
| Build | Ubuntu 24.04 (x86_64), Windows | Links the native app without bundling on pull requests; release runs call `installers.yml` instead |
| macOS (Rust tests and build) | macOS (Apple silicon) | `cargo test`, so code behind `#[cfg(target_os = "macos")]` is tested as well as built, then links the app without bundling on pull requests. One job, so each run takes one of the five macOS runners GitHub allows an account at a time |

Checks measures coverage while it runs the tests. `npm run test:coverage` fails below 90% of lines or 83% of branches. `cargo llvm-cov` (pinned in `ci.yml`) prints a line summary in the job log and fails below 59% of lines (1 point below the coverage measured when the floor was set, and never above 68%; raise it as Rust code gains tests). The HTML and lcov reports for both are uploaded as one `coverage` artifact, even when a test or a floor fails.

On Linux, [`.github/scripts/install_linux_deps.py`](../.github/scripts/install_linux_deps.py) installs the Tauri build dependencies with bounded downloads, falling back to a second Ubuntu mirror when the first is slow or broken. It skips translated package descriptions so an out-of-sync translation index cannot block the build.

### Packaging

Pull requests run `ci.yml`, which links the native app with `tauri build --no-bundle` and produces no installers. That CI step disables link-time optimisation and uses 16 Cargo codegen units.

[`.github/workflows/installers.yml`](../.github/workflows/installers.yml) (**Build installers**) is an independent workflow that builds installers with the shipping profile in `Cargo.toml` and uploads them as one artifact per runner (`nimble-<runner>`): `.deb`, `.rpm` and `.AppImage` for x86_64 Linux, `.msi` for Windows, and an Apple silicon `_aarch64.dmg` for macOS. macOS builds target `aarch64-apple-darwin` only, so Rust compiles once rather than building both Apple silicon and Intel binaries.

Run **Build installers** on demand whenever a branch changes packaging inputs (`src/nimble/src-tauri/` outside `src/` and `tests/`, a binary in `src/bin/`, `.github/scripts/`, `.github/actions/`, workflows, `package.json`, `package-lock.json`, `.cargo/` or `.gitattributes`) or needs downloadable installers. Open **Actions → Build installers → Run workflow** on GitHub and choose a platform (`all`, `linux`, `windows` or `macos`), or from a terminal:

```sh
gh workflow run installers.yml --ref my-branch
gh workflow run installers.yml --ref my-branch -f platform=windows
```

Release runs (`release.yml`) call `ci.yml` with `version` and `release_id`, which calls `installers.yml` to build and upload signed installers for all three platforms before publishing.

## Docs site

The site in `src/nimble-docs/` is built with [Starlight](https://starlight.astro.build/) and served from GitHub Pages at <https://kerwincarpede.github.io/nimble/>, so every link inside it starts with the `/nimble` base. It has a splash home page (`src/content/docs/index.mdx`) and the Install page (`src/content/docs/install.mdx`, served at `/nimble/install/`). It is a workspace of the root `package.json`, so its dependencies are in the one lockfile. To preview it, from the repository root:

```sh
npm ci
cd src/nimble-docs
npm run dev     # or: npm run build, into dist/
```

[`.github/workflows/docs.yml`](../.github/workflows/docs.yml) builds the site on pull requests that change it or the lockfile, and deploys it to GitHub Pages when such a change reaches `main`. Pages uses **GitHub Actions** as its source (`gh api -X POST repos/kerwincarpede/nimble/pages -f build_type=workflow`). `ci.yml` and `release.yml` skip changes that touch only the site, so a docs change is never released.

### One-line installer

`src/nimble-docs/public/install.sh` is served at <https://kerwincarpede.github.io/nimble/install.sh>, for `curl -fsSL https://kerwincarpede.github.io/nimble/install.sh | sh`. It is POSIX `sh`, wrapped in `main()` so a download cut short runs nothing. It reads `latest.json` from the latest (Stable) release, the manifest the updater uses, and installs the package for the machine from it:

| Platform | What it installs |
| --- | --- |
| macOS (Apple silicon only) | The `darwin-aarch64-app` `.app.tar.gz`, unpacked into `/Applications` without the quarantine flag, so Gatekeeper does not ask. An Intel Mac is refused. |
| Linux with `apt` | The `.deb`, through `sudo` unless run as root |
| Linux with `dnf` or `zypper` | The `.rpm`, through `sudo` unless run as root |
| Any other Linux | The AppImage in `~/.local/bin`, with an app menu entry and icon |

It then opens Nimble. It needs `curl`, `tar`, and `jq` or `python3`. [`.github/workflows/install.yml`](../.github/workflows/install.yml) runs ShellCheck on it and installs the latest release with it on macOS, Ubuntu (`.deb`), Fedora (`.rpm`) and Arch Linux (AppImage), for pull requests that change it or that workflow.

## Releases

Each non-docs push to `main`, such as a merged code pull request, is released as an Edge build: a [GitHub release](https://github.com/kerwincarpede/nimble/releases) of that commit, marked as a pre-release and never as the latest release, with the installers attached (`.msi` for Windows, an Apple silicon `_aarch64.dmg` for macOS, and `.AppImage`, `.deb` and `.rpm` for x86_64 Linux). Copies on the Edge channel update to them. A Stable release is an Edge release promoted later, with the same installers (see [Promoting to Stable](#promoting-to-stable)), and installed copies offer only those.

[`.github/workflows/release.yml`](../.github/workflows/release.yml) has three jobs:

| Job | What it does |
| --- | --- |
| Version | Reserves the next version and opens a draft release for it |
| CI | Runs `ci.yml` with that `version` and `release_id`: every check, and installers for all three platforms uploaded into the draft |
| Publish release | Writes `latest.json`, attaches it, and publishes the draft as an Edge pre-release, which creates its tag |

Only the short Version job runs one at a time (`queue: max`); two installer pipelines can run together. Every code merge keeps its release, even if a later one finishes first.

To force a bump the commits would not give, or to retry a failed release, open **Actions → Release → Run workflow**, or from a terminal:

```sh
gh workflow run release.yml -f bump=minor  # force patch, minor or major
gh run watch                               # follow it
```

A release runs only from `main`, and refuses a commit that is already released. The **Protect release tags** ruleset lets publishing a draft create a `v*` tag, but no one can update or delete one afterwards.

### Versions

Versions come from published `v*` tags and from drafts that reserve versions for builds still running. [`.github/scripts/release_version.py`](../.github/scripts/release_version.py) walks main's first-parent history from the nearest reservation, skipping docs-only commits (the site in `src/nimble-docs/`, `docs/` or Markdown, as `release.yml` skips), so each code merge takes its own version in commit order. The default `auto` bump takes the highest [Conventional Commits](https://www.conventionalcommits.org/) bump from the commit message and any commits it merges, including the subjects GitHub lists in a squash message:

| Conventional Commit marker | Bump |
| --- | --- |
| `!` after the type, or a `BREAKING CHANGE:` footer | major |
| `feat:` | minor |
| anything else | patch |

The first release, made while main has no `v*` tag or draft, takes the version in `src/nimble/src-tauri/tauri.conf.json` (0.1.0), however many commits came before it. CI stamps the reserved version into `tauri.conf.json` before building, so no version field is bumped by hand.

A failed or cancelled run removes its own unfinished draft and records the commit and version under a `release-reservations/v*` tag. Choose **Re-run all jobs** to recreate the draft and rebuild its assets with the same version. If cleanup could not run, publishing a later version removes older drafts after a day. The notes of each release open with a one-line **Edge build** paragraph.

Release titles say which channel a release is on; tags and installers keep the plain version. An Edge release is titled with its version and how many Edge releases it is since the current Stable one, for example `0.15.9-rc-3` for the tag `v0.15.9`; a draft still building is titled `0.15.9 (building)`. Lower versions still building count, so overlapping releases get different numbers. [`.github/scripts/release_titles.py`](../.github/scripts/release_titles.py) picks the title and finds the abandoned drafts. Promotion renames the release to its plain version, `0.15.9`.

Before publishing, the workflow cleans up GitHub's generated **What's Changed** list: it removes Conventional Commits prefixes and skips `ci`, `docs`, `chore`, `build`, `refactor`, `style` and `test` entries. Releases are immutable once published, so every asset, `latest.json` included, is attached first.

### Promoting to Stable

[`.github/workflows/promote.yml`](../.github/workflows/promote.yml) makes an Edge release the latest release, which installed copies update to. Nothing is rebuilt. Run it from `main` with **Actions → Promote to Stable → Run workflow**, or:

```sh
gh workflow run promote.yml                  # the newest Edge release
gh workflow run promote.yml -f version=0.2.1 # a chosen one
```

It runs in the `stable` environment, which only `main` may deploy to, and waits there until the owner approves it. [`.github/scripts/promote.py`](../.github/scripts/promote.py) picks the newest `v*` pre-release when no version is given, and refuses a draft or any version not newer than the current Stable release. [`.github/scripts/check_manifest.py`](../.github/scripts/check_manifest.py) checks that the release's `latest.json` has the right version and a signed HTTPS package for every platform. The workflow then drops the **Edge build** line from the notes, renames the release to its plain version, and marks the release as the latest and no longer a pre-release.

### Homebrew cask

Homebrew users install the Apple silicon `_aarch64.dmg` through the cask in [kerwincarpede/homebrew-tap](https://github.com/kerwincarpede/homebrew-tap), `Casks/nimble.rb` (`brew install --cask kerwincarpede/tap/nimble`). After publishing, promotion downloads the promoted release's `.dmg`, renders the cask for it with [`.github/scripts/homebrew_cask.py`](../.github/scripts/homebrew_cask.py) and pushes it to the tap, so Homebrew installs only Stable. The cask depends on `arch: :arm64`, sets `auto_updates true` because Nimble updates itself (so `brew upgrade` leaves it alone), clears the quarantine flag in a `postflight` so Nimble opens without the Gatekeeper prompt, and lists the app's data and its Start at login LaunchAgent for `brew uninstall --zap`.

The push needs the `HOMEBREW_TAP_TOKEN` secret in the `stable` environment: a fine-grained token with **Contents: Read and write** on `kerwincarpede/homebrew-tap` only. Without it, the release is still promoted, the run shows a notice, and the cask stays as it was. The cask is pushed after the release is published, so if that push fails, running the workflow again is refused (the version is already Stable): render the cask by hand and commit it to the tap:

```sh
gh release download v0.2.1 -p '*_aarch64.dmg'
python3 .github/scripts/homebrew_cask.py --version 0.2.1 \
  --url https://github.com/kerwincarpede/nimble/releases/download/v0.2.1/Nimble_0.2.1_aarch64.dmg \
  --sha256 "$(shasum -a 256 Nimble_0.2.1_aarch64.dmg | cut -d' ' -f1)" > nimble.rb
```

### Updates

Installed copies update themselves with Tauri's [updater plugin](https://v2.tauri.app/plugin/updater/), driven from Rust (`src/nimble/src-tauri/src/update.rs`). Each copy has an update channel, saved as `updateChannel` in `settings.toml`, and changed with **Update channel** in **Settings → Updates** (`update_channel` and `set_update_channel`). `check_update` reads the chosen channel's manifest and keeps the update it finds:

- **Stable** reads the latest release's manifest, `https://github.com/kerwincarpede/nimble/releases/latest/download/latest.json`, the same address as `plugins.updater.endpoints` in `tauri.conf.json`.
- **Edge** lists releases from `https://api.github.com/repos/kerwincarpede/nimble/releases`, picks the highest published `vX.Y.Z` tag that has a `latest.json` (drafts and unfinished releases are skipped, and releases can finish out of order), and reads `https://github.com/kerwincarpede/nimble/releases/download/v<version>/latest.json`. The request is unauthenticated, so GitHub's limit of 60 an hour per address applies.

The updater only offers a version newer than the running one, so moving from Edge back to Stable keeps the Edge version until Stable passes it. Switching channel forgets the pending update, and a check that started before the switch keeps nothing. `check_update` returns the update's version, its date and the `changes` its `latest.json` lists for each version since the running one (falling back to its notes). `install_update` downloads and installs the package for the platform and installer type, reporting the download's progress over a Tauri `Channel` at most every 100 ms.

The page (`src/nimble/src/app/useUpdates.ts`) checks at startup, every six hours and on **Check now**, and shows the version and channel immediately to the right of **Settings** in the toolbar. A check never opens anything by itself. When there is a newer version, the version button becomes an **Update available** chip in the same spot, which opens the **Updates** dialog (`src/nimble/src/app/UpdateDialog.tsx`) with what the update brings, **Later** and **Install and restart**. While it installs, the dialog and the chip show the download's progress; then Nimble restarts with `relaunch()` from the process plugin. **Later** only closes the dialog: the chip stays until the update is installed. **Check now** and **Install…** in **Settings → Updates** open the same dialog, which also says when Nimble is up to date and why a check or an install failed, including the 404 before the first Stable release.

A release builds the update packages because CI turns on `bundle.createUpdaterArtifacts` when it stamps the version: the `.app.tar.gz` on macOS, and the installers themselves elsewhere, each with a `.sig`. The publish job writes `latest.json` from those signatures ([`.github/scripts/updater_manifest.py`](../.github/scripts/updater_manifest.py)) and refuses to publish a release that is missing macOS, Linux or Windows.

### Signing

Releases run in the `release` environment, which only `main` may deploy to. Its secrets:

| Secret | What it is |
| --- | --- |
| `TAURI_SIGNING_PRIVATE_KEY`, `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | The updater key. The updater accepts only packages signed with it; its public half is `plugins.updater.pubkey` in `tauri.conf.json` |
| `MACOS_CERTIFICATE`, `MACOS_CERTIFICATE_PASSWORD` | The "Nimble Self-Signed Code Signing" certificate, a base64 `.p12`, and its password |

Pull request builds get neither, so they make no update packages and sign the macOS app ad-hoc.

macOS remembers permissions and keychain access by an app's signature. An ad-hoc signature is tied to one exact build, so every update would look like a new app; the certificate gives every release the same identity. Tauri's own `APPLE_CERTIFICATE` import accepts only Apple-issued certificates, so CI imports this one into a temporary keychain itself, hands its name to Tauri as `APPLE_SIGNING_IDENTITY`, and fails the build if the signature is not tied to it. An `APPLE_SIGNING_IDENTITY` secret (a paid certificate) would take precedence. The certificate was made once with [`.github/scripts/make_macos_signing_cert.sh`](../.github/scripts/make_macos_signing_cert.sh), valid for 20 years; the script passes `-legacy` to `openssl pkcs12` only when that openssl supports it, since macOS reads only the older encryption.

**Never regenerate either one.** A new updater key strands every installed copy, which then has to be updated by hand; a new certificate makes macOS treat Nimble as a new app. The owner keeps the backups in `~/.nimble-signing/`: `updater.key`, `updater.key.pub` and `updater.password` for the updater key, and `nimble-signing.p12`, `nimble-signing.password` and `cert.pem` for the certificate.

The desktop executable dispatches [window manager CLI commands](window-manager-cli.md) before Tauri starts. To exercise a local build, run the binary with `install-cli`, then use the installed command with the settings window closed. Use `uninstall-cli` before removing the build.
