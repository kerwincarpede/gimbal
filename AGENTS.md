# AGENTS.md

Nimble is a Tauri 2 desktop app for managing Workspaces, Benches and Leader Cuts on Windows, macOS and Linux: a Rust backend in `src/nimble/src-tauri/`, a React + TypeScript frontend in `src/nimble/src/`, and a Starlight docs site in `src/nimble-docs/`, served at https://kerwincarpede.github.io/nimble/ with the one-line installer `install.sh`. The root is an npm workspace with the one lockfile.

## Code and UI glossary

- **Workspace** is a named group of live windows. The manager still uses `desk` internally. In new configuration, use `[workspaces]` in `tiling.toml` and `workspace-*` commands.
- **Bench** is a saved recipe for apps, commands and window placement. The Rust `workspace` module, TypeScript `workspace/` folder and `workspace` config namespace still refer to Bench recipes. New recipes go in `benches.toml`. The old filename `workspaces.toml` also holds Bench recipes.

## Rules that are never broken

- **Every merge to `main` ships.** Nothing lands with a failing check. Merge only what is ready for users.
- **Three platforms, every time.** Code must build and behave on Windows, macOS and Linux (X11 and Wayland). Platform code sits behind `#[cfg(...)]` with a fallback for the others.
- **Nothing leaves the computer silently.** Update checks run at startup and every six hours: Stable reads `latest.json` from the latest GitHub release; Edge first lists releases from the GitHub releases API (`api.github.com/repos/kerwincarpede/nimble/releases`), then reads the newest one's `latest.json`. On macOS, [AI usage](docs/ai-usage.md) checks only providers the user added: at the chosen interval while a visible bar shows the widget (Claude at most every 10 minutes, and every provider backs off for 10 to 30 minutes after a 429), on panel open only when a check is due, or on Refresh. The last good readings are saved locally, so a restart does not check again until one is due. Nimble directly calls `https://api.anthropic.com/api/oauth/usage` for Claude and `https://api.github.com/copilot_internal/user` for Copilot. The local Codex app-server handles `https://chatgpt.com/backend-api/wham/usage` and login refresh at `https://auth.openai.com/oauth/token`; the Antigravity CLI's `/usage` handles quota calls to `cloudcode-pa.googleapis.com` (including `v1internal:retrieveUserQuota`) and login refresh at `https://oauth2.googleapis.com/token`. Beyond that, only an action the user configured and then chose to run may reach the network: a URL handed to the system browser or another app, or a command, including a command key, a hook, or a Workspace `enter` or `leave` action (command, Bench, app or URL) in `tiling.toml`, run on macOS when you switch Workspaces. No analytics, no telemetry, no cloud account, no background discovery. Any new network request is added to this rule in the same PR.
- **Never touch the signing setup.** Leave the updater key, the macOS certificate and their secrets alone, and never regenerate them. Losing them strands every installed copy. The secrets live in the `release` environment, with backups in `~/.nimble-signing/`.
- **Keep startup thin.** `lib.rs` `run()` only wires modules together; logic lives in modules with their own tests.

## Checks

Run these before you push. CI runs the same ones:

```sh
npm ci                                   # repository root
python3 -m unittest discover .github/scripts
cd src/nimble
npm run verify:frontend                   # lint and production build concurrently
npm run test:coverage
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml
```

`npm run test:coverage` fails below 90% of lines or 83% of branches. CI runs the Rust tests under `cargo llvm-cov`, which needs the `llvm-tools-preview` rustup component, instead of `cargo test`, and fails below 59% of lines.

## CI

`.github/workflows/ci.yml` runs Checks on Linux, the Rust tests on Windows and macOS, and links the app without bundling on three runners for every pull request. macOS tests and links in one job, since GitHub runs at most five macOS jobs at a time per account.

`.github/workflows/installers.yml` is the separate installer check. Pull requests do not run it automatically. Run it on your branch whenever a change touches packaging inputs (`src-tauri/` outside `src/` and `tests/`, a binary in `src-tauri/src/bin/`, `.github/scripts/`, `.github/actions/`, workflows, `package.json`, `package-lock.json`, `.cargo/` or `.gitattributes`) or needs downloadable installers:

```sh
gh workflow run installers.yml --ref <branch>
gh workflow run installers.yml --ref <branch> -f platform=windows   # all, linux, windows or macos
```

Use `-f platform=<platform>` when only one platform's packaging changed; use `all` (the default) for shared packaging changes. Releases (`release.yml`) always run `installers.yml` on all three platforms before publishing. See [docs/development.md](docs/development.md#ci).

`.github/workflows/docs.yml` builds the docs site on PRs and deploys it to GitHub Pages from `main`; `install.yml` smoke-tests `install.sh` on macOS and three Linux distributions. `ci.yml` and `release.yml` skip changes that touch only `src/nimble-docs/`. See [docs/development.md](docs/development.md#docs-site).

## Releases

Every non-docs merge to `main` runs `.github/workflows/release.yml`, which publishes a signed Edge pre-release with `latest.json`, which copies on the Edge channel update to. `.github/workflows/promote.yml` makes a chosen Edge release Stable in the `stable` environment. Installed copies check their channel (Stable by default, or Edge) at startup and every six hours, and ask before installing an update. The signing secrets live in the `release` environment, with backups in `~/.nimble-signing/`. See [docs/development.md](docs/development.md#releases).

## Read before you start

Load only what the task touches.

| When you are... | Read |
| --- | --- |
| Changing Rust in `src-tauri/` | [docs/standards/rust.md](docs/standards/rust.md) |
| Changing the frontend in `src/nimble/src/` | [docs/standards/frontend.md](docs/standards/frontend.md) |
| Designing UI, motion, the mark or the app icon | [docs/standards/design.md](docs/standards/design.md) |
| Writing UI text, docs or a PR title | [docs/standards/writing.md](docs/standards/writing.md) |
| Branching, committing or opening a PR | [docs/standards/pull-requests.md](docs/standards/pull-requests.md) |
| Setting up or running the app | [docs/development.md](docs/development.md) |
| Changing releases, promotion, signing or updates | [docs/development.md](docs/development.md#releases) |
