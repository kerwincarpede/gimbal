# Gimbal

Gimbal is a cross-platform workspace and profile manager for orchestrating applications, windows, and browser sessions across **macOS**, **Windows**, and **Linux**.

## Core Concept

Set up profiles for work, personal projects or any group of apps and resources you open together. Activate a profile from the Gimbal window to reuse apps Gimbal can identify, open missing apps and run trusted startup commands. See [Workspace profiles](docs/workspaces.md) for setup and platform details.

## Planned Capabilities

- **Cross-Platform Workspace Integration**
  - **macOS:** Native Spaces support with first-class AeroSpace and SketchyBar integration
  - **Windows:** Virtual Desktops orchestration
  - **Linux:** Virtual workspaces and tiling window manager integration
- **Monitor-Aware Environment Profiles:** Adapt layouts to your connected displays (e.g., ultrawide, dual-desk, or laptop-only)
- **Simple App Startup Commands:** Declaratively launch and position applications as part of any profile
- **Browser Tab Group Launching:** Open Chrome and Microsoft Edge URLs directly into named tab groups
- **Instant Profile Switching:** Switch profiles via keyboard shortcuts—rearranging already-open apps and launching missing ones

## Install

Gimbal is in early development. Today it offers leader menus: choose a shortcut, build menus of keys, and press the shortcut anywhere to open an application, folder or URL (including `raycast://` links) or run a command. Each action can have a different target on macOS, Windows and Linux. Commands run only after you choose **Trust this command**, and importing a configuration never trusts or runs anything.

Closing the window keeps Gimbal running in the tray or menu bar; choose **Quit Gimbal** there or in **Settings** to quit. Where there is no tray, open Gimbal again to bring the window back. **Start at login** is off until you turn it on.

Download the installer for your platform from the [latest release](https://github.com/kerwincarpede/gimbal/releases/latest): `.msi` or `-setup.exe` for Windows, `_aarch64.dmg` for macOS (Apple silicon only), and `.AppImage`, `.deb` or `.rpm` for Linux. The installers are not signed with a paid certificate, so Windows SmartScreen and macOS Gatekeeper warn on first launch.

Installed copies check for a new Stable release at startup and ask before installing it. Every merge to `main` is also published as an Edge pre-release on the [releases page](https://github.com/kerwincarpede/gimbal/releases); install those by hand to try changes early.

## Development

See [docs/development.md](docs/development.md) for building, checks, CI and releases.
