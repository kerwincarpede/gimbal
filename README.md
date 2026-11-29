# Gimbal

Gimbal is a cross-platform workspace and profile manager for organising applications, window layouts, folders, URLs and startup commands across **macOS**, **Windows** and **Linux**.

## What Gimbal does today

- **Workspace profiles and monitor-aware layouts:** Set up named profiles with platform-specific applications, folders, URLs and trusted startup commands. Configure display-topology layouts with work-area-relative window placements on Windows, macOS and Linux X11, or an optional trusted compositor command on Wayland. See [Workspace profiles](docs/workspaces.md) for setup, fallback behaviour and platform details.
- **Leader menus:** Choose a shortcut, build nested menus of keys, and press the shortcut anywhere to open an application, folder or URL (including `raycast://` links) or run a trusted command, or activate a workspace profile or restore its layout. Each action can have a different target on macOS, Windows and Linux. Commands run only after you choose **Trust this command**, and importing a configuration never trusts or runs anything.
- **Background operation:** Closing the window keeps Gimbal running in the tray or menu bar; choose **Quit Gimbal** there or in **Settings** to quit. Where there is no tray, open Gimbal again to bring the window back. **Start at login** is off until you turn it on.

Gimbal operates in your current desktop session and does not switch native virtual desktops or Spaces, integrate with AeroSpace or SketchyBar, or manage browser tab groups.

## Install

Download the installer for your platform from the [latest release](https://github.com/kerwincarpede/gimbal/releases/latest): `.msi` or `-setup.exe` for Windows, `_aarch64.dmg` for macOS (Apple silicon only), and `.AppImage`, `.deb` or `.rpm` for Linux. The installers are not signed with a paid certificate, so Windows SmartScreen and macOS Gatekeeper warn on first launch.

Installed copies check for a new Stable release at startup and ask before installing it. Every merge to `main` is also published as an Edge pre-release on the [releases page](https://github.com/kerwincarpede/gimbal/releases); install those by hand to try changes early.

## Development

See [docs/development.md](docs/development.md) for building, checks, CI and releases.
