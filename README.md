# Nimble

Nimble is a cross-platform bench and leader-key manager for organising applications, window layouts, folders, URLs and startup commands across **macOS**, **Windows** and **Linux**.

## What Nimble does today

Nimble's window has two places, **Benches** and **Leader Cuts**, with **Settings** behind the gear (`⌘ ,` on macOS, `Ctrl ,` on Windows and Linux). On first launch, a welcome dialogue opens over Benches and guides you through permissions, your main leader and your first bench. Every step is optional: **Skip setup** is always there, and Nimble remembers that you skipped or finished it.

- **Benches:** A bench opens the apps, folders, websites and commands a project needs, then puts each window where it belongs. Start one **From what's open now** and Nimble fills in the apps and where their windows are, or start blank. Maintain it in place: changes save as you go, items show whether they are ready on this computer, **Launch** opens every item, and **Switch** warms up missing apps while keeping open windows in place. Window layouts follow the displays you have connected on Windows, macOS and Linux X11; on Wayland Nimble can run a compositor command instead. See [Benches](docs/workspaces.md).
- **Leader Cuts:** A leader is a key that opens its own menu, and you can have as many as you like, such as tapping `Right ⌘` for apps and links and holding `Tab` for benches. Press it anywhere, then single keys walk the menu to open an app, folder or website (including `raycast://` links), run a command, or launch, switch, go back, reapply or rearrange a bench. Build menus on a keyboard map. On macOS, Nimble can also turn `Caps Lock` (or another modifier key) into a Hyper key (`⌃⌥⇧⌘` or `⌃⌥⌘`) with Quick Press and Secure Input Compatibility. Choose **Hyper shortcuts** beside your leaders to assign actions and menus on the keyboard map, then hold Hyper with a key to use them. See [Leader keys](docs/leader-keys.md).
- **Persistent workspaces and CLI bench switching:** On macOS, switch between named desks (`[desks]`) and send windows across displays with the [window manager CLI](docs/window-manager-cli.md#persistent-desks-on-macos). Desks stay available when empty. Choose **Bring all windows back** in the menu bar to recover the visible arrangement. Across **macOS**, **Windows** and **Linux** (Unix builds), `nimble bench-switch <name>`, `nimble bench-back` and `nimble bench-reapply` also switch and reapply saved benches from the CLI without enabling tiling.
- **Background operation:** Closing the window keeps Nimble running in the tray or menu bar so your leaders keep working; choose **Quit Nimble** there. Where there is no tray, open Nimble again to bring the window back. **Start at login** is off until you turn it on.
- **Appearance:** Choose **Auto**, **Light** or **Dark** and the text size in **Settings → Appearance**. **Auto** follows your computer.

Nimble operates in your current desktop session and does not switch native virtual desktops or Spaces, integrate with AeroSpace or SketchyBar, or manage browser tab groups.

## Install

See the [Install page](https://kerwincarpede.github.io/nimble/install/) for every way to install Nimble. On macOS (Apple silicon only) and Linux, one command installs the latest release and opens it, with no Gatekeeper prompt on macOS:

```sh
curl -fsSL https://kerwincarpede.github.io/nimble/install.sh | sh
```

With [Homebrew](https://brew.sh) on macOS (Apple silicon only):

```sh
brew install --cask kerwincarpede/tap/nimble
```

Or download the installer for your platform from the [latest release](https://github.com/kerwincarpede/nimble/releases/latest): `.msi` or `-setup.exe` for Windows, `_aarch64.dmg` for macOS, and `.AppImage`, `.deb` or `.rpm` for Linux. The installers are not signed with a paid certificate, so Windows SmartScreen and macOS Gatekeeper warn on first launch; the Install page shows how to open them.

Installed copies check for updates at startup and every six hours, and ask before installing one. Every merge to `main` is also published as an Edge pre-release on the [releases page](https://github.com/kerwincarpede/nimble/releases); to get those as updates, choose **Edge** under **Update channel** in **Settings → Updates**. The toolbar shows the version you're running and its channel.

## Development

See [docs/development.md](docs/development.md) for building, checks, CI and releases.

On macOS, use `nimble status` to inspect the running app or `nimble subscribe` to follow focus, display and ownership changes with settings closed. `nimble enable` tiles visible windows as they open and close, with `nimble pause` and `nimble restore` to stop. See the [CLI guide](docs/window-manager-cli.md) for installation and the versioned output.
