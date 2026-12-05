# Nimble

Nimble is a cross-platform Bench and leader-key manager for organising applications, window layouts, folders, URLs and startup commands across **macOS**, **Windows** and **Linux**.

## What Nimble does today

Nimble's window has **Workspaces**, **Benches**, **Leader Cuts** and **Focus**, with **Settings** behind the gear (`⌘ ,` on macOS, `Ctrl ,` on Windows and Linux). On first launch, a welcome dialogue opens and guides you through permissions, your main leader and your first Bench. Every step is optional: **Skip setup** is always there, and Nimble remembers that you skipped or finished it.

- **Benches:** A bench opens the apps, folders, websites and commands a project needs, then puts each window where it belongs. Start one **From what's open now** and Nimble fills in the apps and where their windows are, or start blank. Maintain it in place: changes save as you go, items show whether they are ready on this computer, **Launch** opens every item and shows its progress, and **Switch** warms up missing apps while keeping open windows in place. Window layouts follow the displays you have connected on Windows, macOS and Linux X11; on Wayland Nimble can run a compositor command instead. See [Benches](docs/workspaces.md).
- **Leader Cuts:** Assign keys to open menus for apps, folders, websites and commands, or to launch, switch, go back, reapply or rearrange a bench. Build menus on a keyboard map. On macOS, Windows and X11, tap or hold a leader key to open its menu, or hold it and press an assigned character to choose directly. Use **Configure Hyper key** to turn `Caps Lock` or another modifier into Hyper and choose what a quick tap does. Choose **Hyper shortcuts** to assign actions and menus. macOS also offers **Secure Input Compatibility**. Wayland uses [shortcut leaders and optional Hyper through keyd](docs/leader-keys.md#hyper-on-wayland-with-keyd). See [Leader keys](docs/leader-keys.md).
- **Workspaces:** Create, rename and reorder named groups of windows, choose a colour, set a preferred display. Workspaces and their actions are editable on Windows, macOS and Linux. On macOS, Nimble manages windows from the moment it starts, and switching Workspaces hides the other Workspaces’ windows. On macOS, switching to or leaving a Workspace can run its actions: run a command, switch to a Bench, open an app or open a URL. With an empty list, each display tiles as one group. Under **Setup**, choose Tiles or Accordion, record each Workspace's switch and send-and-follow keys, set the gaps between windows and around each display, and set up the commands that run when the focused Workspace or window changes. **App rules** makes an app **Float on its Workspace** or **Exclude from management** without writing TOML: pick the app you used last, search installed apps, or enter an ID by hand. It also sets the overlay app that follows focus. The strip at the top says what Nimble is doing with your windows, why, and what to do next. Use the [window manager CLI](docs/window-manager-cli.md#persistent-workspaces-on-macos) to switch and send windows across displays, step with `--no-wrap`, or configure keys, hooks and Workspace actions. Choose **Bring all windows back** to recover hidden windows. A [SketchyBar subscriber](docs/window-manager-cli.md#sketchybar) can read live Workspace, display and focused-window app data. On macOS and Linux, `nimble bench-switch <name>`, `nimble bench-back` and `nimble bench-reapply` switch and reapply saved Benches.
- **Configuration:** New Bench recipes use `benches.toml`. Existing `workspaces.toml` files, `[desks]` tables and `desk-*` commands still work. See [upgrading an existing configuration](docs/window-manager-cli.md#upgrading-an-existing-configuration).
- **Background operation:** Closing the window keeps Nimble running in the tray or menu bar so your leaders keep working; choose **Quit Nimble** there. Where there is no tray, open Nimble again to bring the window back. **Start at login** is off until you turn it on. On macOS, Nimble turns window management on whenever you open it; turn on **Resume window management at login** separately to do the same when it starts from its login item. This preference stays local to the installation. On macOS, `` ⌥ ` `` shows or hides Nimble's window.
- **Appearance:** Choose **Auto**, **Light** or **Dark** and the text size in **Settings → Appearance**. **Auto** follows your computer.

Nimble operates in your current desktop session and does not switch native virtual desktops or Spaces, or manage browser tab groups.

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

See [docs/development.md](docs/development.md) for building, checks, CI and releases. Use the [macOS cutover test sheet](docs/daily-driver-cutover.md) to verify an installed release before enabling window management at login.

On macOS, use `nimble status` to inspect the running app or `nimble subscribe` to follow focus, display and ownership changes with settings closed. `nimble enable` tiles visible windows as they open and close, with `nimble pause` and `nimble restore` to stop. See the [CLI guide](docs/window-manager-cli.md) for installation and the versioned output.
