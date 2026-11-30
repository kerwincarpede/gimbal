# Gimbal

Gimbal is a cross-platform workspace and profile manager for organising applications, window layouts, folders, URLs and startup commands across **macOS**, **Windows** and **Linux**.

## What Gimbal does today

Gimbal's window has two places, **Workspaces** and **Leader Cuts**, with **Settings** behind the gear (`⌘ ,` on macOS, `Ctrl ,` on Windows and Linux). A first-run setup walks you through permissions, your main leader and your first workspace; **Skip setup** is always there.

- **Workspaces:** A workspace opens the apps, folders, websites and trusted commands a project needs, then puts each window where it belongs. Start one **From what's open now** and Gimbal fills in the apps and where their windows are, or start blank. Maintain it in place: changes save as you go, items show whether they are ready on this computer, and **Launch** shows each item's progress. Window layouts follow the displays you have connected on Windows, macOS and Linux X11; on Wayland Gimbal can run a trusted compositor command instead. See [Workspaces](docs/workspaces.md).
- **Leader Cuts:** A leader is a key that opens its own menu, and you can have as many as you like, such as tapping `Right ⌘` for apps and links and holding `Tab` for workspaces. Press it anywhere, then single keys walk the menu to open an app, folder or website (including `raycast://` links), run a trusted command, or launch a workspace or rearrange its windows. Build menus on a keyboard map. On macOS, `Caps Lock` can also be your leader and a Hyper key (`⌃⌥⇧⌘`) in every app, in place of Raycast's. See [Leader keys](docs/leader-keys.md).
- **Command trust:** Commands run only after you switch on **Trust this command**. Editing a command turns trust off again, and importing a configuration never trusts or runs anything.
- **Background operation:** Closing the window keeps Gimbal running in the tray or menu bar so your leaders keep working; choose **Quit Gimbal** there or in **Settings**. Where there is no tray, open Gimbal again to bring the window back. **Start at login** is off until you turn it on.

Gimbal operates in your current desktop session and does not switch native virtual desktops or Spaces, integrate with AeroSpace or SketchyBar, or manage browser tab groups.

## Install

See the [Install page](https://kerwincarpede.github.io/gimbal/install/) for every way to install Gimbal. On macOS (Apple silicon only) and Linux, one command installs the latest release and opens it, with no Gatekeeper prompt on macOS:

```sh
curl -fsSL https://kerwincarpede.github.io/gimbal/install.sh | sh
```

With [Homebrew](https://brew.sh) on macOS (Apple silicon only):

```sh
brew install --cask kerwincarpede/tap/gimbal
```

Or download the installer for your platform from the [latest release](https://github.com/kerwincarpede/gimbal/releases/latest): `.msi` or `-setup.exe` for Windows, `_aarch64.dmg` for macOS, and `.AppImage`, `.deb` or `.rpm` for Linux. The installers are not signed with a paid certificate, so Windows SmartScreen and macOS Gatekeeper warn on first launch; the Install page shows how to open them.

Installed copies check for updates at startup and every six hours, and ask before installing one. Every merge to `main` is also published as an Edge pre-release on the [releases page](https://github.com/kerwincarpede/gimbal/releases); to get those as updates, choose **Edge** under **Update channel** in **Settings → Updates**. The toolbar shows the version you're running and its channel.

## Development

See [docs/development.md](docs/development.md) for building, checks, CI and releases.
