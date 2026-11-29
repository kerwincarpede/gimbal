# Developing Gimbal

Gimbal is built with Rust and [Tauri 2](https://tauri.app/), with a React + TypeScript frontend. This page covers building it from source and running the checks.

## Layout

| Path | Contents |
| --- | --- |
| `package.json` | npm workspace root over `src/*`; holds the one lockfile |
| `src/gimbal/` | The Tauri project |
| `src/gimbal/src/` | Frontend: React + TypeScript + Vite. `app/` holds what the window shares, such as the typed commands in `api.ts` |
| `src/gimbal/src-tauri/` | Backend: Rust |
| `src/gimbal/src-tauri/icons/` | App icons, generated from `icons/source/app-icon.svg` (see the README there) |
| `AGENTS.md` | The rules every change follows, and which standard to read for which task |
| `docs/standards/` | The Rust, frontend, writing and PR standards |

## Prerequisites

1. Install [Node.js 22](https://nodejs.org/) and the stable Rust toolchain via [rustup](https://rustup.rs/), with `rustup component add rustfmt clippy`.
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
cd src/gimbal
npm run tauri dev
```

This starts Vite on port 1420 and opens the Gimbal window. Frontend changes reload at once; Rust changes rebuild and restart the app.

The window shows Gimbal's name and tagline, with its name and version in the footer from the `app_info` command. The frontend tests fake the backend with `mockCommands`, so no test needs the Rust side running.

To build an installer for your platform:

```sh
cd src/gimbal
npm run tauri build
```

## Checks

Run these before you push. CI runs the same ones. From the repository root, test the CI scripts:

```sh
python3 -m unittest discover .github/scripts
```

Then, from `src/gimbal/`:

| Command | What it checks |
| --- | --- |
| `npm run lint` | ESLint and `tsc --noEmit` |
| `npm run test` | The Vitest tests |
| `npm run test:coverage` | The Vitest tests, failing below 90% of lines or 83% of branches |
| `npm run build` | The frontend type-checks and bundles |
| `cargo fmt --manifest-path src-tauri/Cargo.toml --check` | Rust formatting |
| `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings` | Rust lints, with warnings as errors |
| `cargo test --manifest-path src-tauri/Cargo.toml` | The Rust tests |

The coverage report is written to `src/gimbal/coverage/`.

CI runs the Rust tests under `cargo llvm-cov` instead of `cargo test`. To measure Rust coverage locally, install [cargo-llvm-cov](https://github.com/taiki-e/cargo-llvm-cov) and the `llvm-tools-preview` rustup component, then run:

```sh
cargo llvm-cov --manifest-path src-tauri/Cargo.toml --summary-only
```

On Windows, Tauri embeds the Common Controls 6 manifest only in the app, so the test executables would fail to start. `build.rs` turns that off and has the linker embed `windows-app-manifest.xml`, the same manifest, in every binary instead.

## CI

[`.github/workflows/ci.yml`](../.github/workflows/ci.yml) runs on every pull request except those that change only `docs/` or Markdown, and never publishes anything. Release builds call it through `workflow_call` with a `version` and a draft `release_id`.

| Job | Runs on | What it does |
| --- | --- | --- |
| Checks | Ubuntu 24.04 | `npm run lint`, the CI script tests, `npm run test:coverage`, `npm run build`, `cargo fmt --check`, `cargo clippy` with warnings as errors, and the Rust tests under `cargo llvm-cov` |
| Rust tests | Windows and macOS | `cargo test`, so code behind `#[cfg(windows)]` and `#[cfg(target_os = "macos")]` is tested as well as built |
| build-route | Ubuntu 24.04 | Decides whether the Build jobs package installers |
| Build | Ubuntu 24.04 (x86_64 and arm64), Windows, macOS (Apple silicon) | Builds the app on each platform |

Checks measures coverage while it runs the tests. `npm run test:coverage` fails below 90% of lines or 83% of branches. `cargo llvm-cov` (pinned in `ci.yml`) prints a line summary in the job log and fails below 59% of lines (1 point below the coverage measured when the floor was set, and never above 68%; raise it as Rust code gains tests). The HTML and lcov reports for both are uploaded as one `coverage` artifact, even when a test or a floor fails.

On Linux, [`.github/scripts/install_linux_deps.py`](../.github/scripts/install_linux_deps.py) installs the Tauri build dependencies with bounded downloads, falling back to a second Ubuntu mirror when the first is slow or broken.

### Packaging

Ordinary pull requests link the native app with `tauri build --no-bundle` and produce no installers. [`.github/scripts/packaging_route.sh`](../.github/scripts/packaging_route.sh) switches a pull request to full packaging when it changes a packaging input:

- anything in `src/gimbal/src-tauri/` outside `src/` and `tests/` (such as `tauri.conf.json`, `Cargo.toml`, icons and `build.rs`), or a binary in `src/bin/`
- `.github/scripts/` or a workflow
- a `package.json`, `package-lock.json`, `.cargo/` or `.gitattributes`

A packaging build runs `tauri-action` and uploads the installers as one artifact per runner (`gimbal-<runner>`): `.deb`, `.rpm` and `.AppImage` for Linux, `.msi` and `-setup.exe` for Windows, and an Apple silicon `_aarch64.dmg` for macOS. macOS builds target `aarch64-apple-darwin` only, so Rust compiles once rather than building both Apple silicon and Intel binaries.

To force packaging for any branch, open **Actions → CI → Run workflow** on GitHub and leave **Build and upload installers on every platform** ticked, or from a terminal:

```sh
gh workflow run ci.yml --ref my-branch -f package=true
```
