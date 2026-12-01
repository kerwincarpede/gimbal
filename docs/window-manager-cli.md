# Window manager CLI

Start Nimble as usual. Closing settings leaves its CLI available. On macOS install the command from the copy of the app you intend to keep.

```sh
/Applications/Nimble.app/Contents/MacOS/nimble install-cli
export PATH="$HOME/.local/bin:$PATH"
nimble status
```

Put the PATH line in your shell profile if needed. The link follows app upgrades at the same location. Before moving or deleting the app, run `nimble uninstall-cli`. Both commands preserve unrelated files at the link path. Linux packages may already provide `nimble`. For an AppImage, run the image with `install-cli` and keep it at a stable path.

| Command | Result |
| --- | --- |
| `nimble status`, `nimble snapshot` | One JSON record describing the current host. |
| `nimble subscribe` | One full snapshot immediately, then a fresh snapshot on change and a heartbeat every 30 seconds of inactivity. |
| `nimble enable` | Requests placement ownership until the app quits. Requires macOS Accessibility access and checks for AeroSpace and yabai. |
| `nimble disable` | Releases ownership. |

Management starts disabled. Taking ownership does not yet move windows. Workspace activations and layout restores temporarily take precedence. While another detected tiler runs, Nimble yields ownership. Linux hosts expose inspection and report unsupported management. Windows returns an unsupported-session error for CLI commands.

Version 1 emits newline-delimited JSON. Each record includes the host state, a revision, capabilities, permission, requested state and current ownership. The snapshot includes the focused bundle ID on macOS, display IDs and work areas where available, and an empty desk list. A null value means the information is unavailable. Nimble samples the desktop once per second. Revisions increase within one process lifetime. Slow subscribers can skip intermediate revisions because every message carries the full state. On disconnect, reconnect and replace your state with the first snapshot, even if its revision is lower.

A stopped host, refused request or lost subscription produces a non-zero exit status. Start the desktop app to establish a new session. The Unix endpoint lives in a private directory at `~/.nimble-ipc/v1.sock`. A client sends a single newline-terminated request such as `{"version":1,"command":"snapshot"}`.
