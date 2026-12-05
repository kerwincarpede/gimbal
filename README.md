# Nimble

Nimble is a cross-platform Bench and leader-key manager for organising applications, window layouts, folders, URLs and startup commands across **macOS**, **Windows** and **Linux**.

## Install

See the [Install page](https://kerwincarpede.github.io/nimble/install/) for every way to install Nimble. On macOS (Apple silicon only) and Linux, one command installs the latest release and opens it, with no Gatekeeper prompt on macOS:

```sh
curl -fsSL https://kerwincarpede.github.io/nimble/install.sh | sh
```

With [Homebrew](https://brew.sh) on macOS (Apple silicon only):

```sh
brew install --cask kerwincarpede/tap/nimble
```

Or download the installer for your platform from the [latest release](https://github.com/kerwincarpede/nimble/releases/latest): `.msi` for Windows, `_aarch64.dmg` for macOS, and `.AppImage`, `.deb` or `.rpm` for x86_64 Linux. The installers are not signed with a paid certificate, so Windows SmartScreen and macOS Gatekeeper warn on first launch; the Install page shows how to open them.

Installed copies check for updates at startup and every six hours, and ask before installing one. Every merge to `main` is also published as an Edge pre-release on the [releases page](https://github.com/kerwincarpede/nimble/releases); to get those as updates, choose **Edge** under **Update channel** in **Settings → Updates**. The toolbar shows the version you're running and its channel.

## Development

See [docs/development.md](docs/development.md) for building, checks, CI and releases.
