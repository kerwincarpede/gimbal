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
| `nimble enable` | Requests placement ownership until the app quits and starts tiling visible windows. Requires macOS Accessibility access and checks for AeroSpace and yabai. |
| `nimble pause` | Keeps ownership but stops moving windows. |
| `nimble resume` | Tiles again, putting every window back into its tile. |
| `nimble restore` | Returns each tiled window to where it was before Nimble first tiled it, then releases ownership. |
| `nimble disable` | Releases ownership and ends a pause. Windows stay where they are. |

Management starts disabled. Workspace activations and layout restores temporarily take precedence. While another detected tiler runs, Nimble yields ownership. Linux hosts expose inspection and report unsupported management. Windows returns an unsupported-session error for CLI commands.

## Tiling on macOS

While Nimble owns placement and is not paused, it tiles the visible windows of every display once per second:

- **Eligible windows** are standard windows of regular, unhidden apps that are not minimised, not full screen, and allow Accessibility to move and resize them. Sheets, dialogs, panels, overlays and Nimble's own windows are left alone.
- **Identity** lasts while the app runs and comes from the Accessibility element, never the title, so windows that share a title keep separate tiles. A window that is hidden, minimised or full screen for a while leaves its tile and rejoins the end of the layout when it returns.
- **Layout.** Each display has its own root. It lays windows side by side on a landscape area and stacks them on a portrait one. New windows join the end of the root with an equal share. When a window closes, single-window groups collapse and groups running the same way as their parent merge into it. With `"layout": "accordion"`, windows overlap, each offset by the accordion padding.
- **Reflow** touches only the displays whose windows, visible area or gaps changed, and moves only windows whose tile changed. Changing `float` or `layout` lays every display out again.
- **Manual moves.** Nimble waits until a moved window has stayed put for a second. A tiled window dropped on another display joins that display's layout; one dropped on its own display goes back into its tile once. A window that comes to rest short of its tile, such as one with a larger minimum size, is left there and is not retried.
- **Displays.** When a display is removed, its windows join the display they now sit on, or the primary display.
- **Permission loss.** If Accessibility access is revoked, Nimble moves nothing and reports `permissionRequired`. When access returns, it places every window again.
- **Focus.** Automatic tiling preserves focus. Window focus commands explicitly raise the selected window.

Nimble never parks windows off screen. Each Accessibility request to an app or window times out after 100 ms, and a read of the desktop stops starting new windows after 500 ms; an app that does not answer in time keeps its last known windows. `nimble restore` returns windows to the frame they had when Nimble first saw them, even if they were hidden or minimised in between.

### Settings

Tiling reads the `tiling` namespace of `nimble.json` on every tick without rewriting any file, so edits apply within a second. All fields are optional; gaps are in points.

```json
{
  "version": 1,
  "namespaces": {
    "tiling": {
      "inner": 8,
      "outer": 10,
      "layout": "tiles",
      "accordionPadding": 30,
      "displays": [
        { "name": "HISENSE", "outer": { "top": 50 } },
        { "name": "SAMSUNG", "outer": { "top": 680, "bottom": 120 } },
        { "id": "37D8832A-2D66-02CA-B9F7-8F30A301B230", "inner": 4 }
      ],
      "float": [
        { "bundleId": "com.apple.systempreferences" },
        { "appName": "Calculator" }
      ]
    }
  }
}
```

| Field | Meaning | Default |
| --- | --- | --- |
| `inner` | Gap between tiles. | `8` |
| `outer` | Gap between tiles and the edge of the visible area: one number, or `top`, `bottom`, `left` and `right`. | `10` |
| `layout` | `tiles` or `accordion` for each display's root. | `tiles` |
| `accordionPadding` | Offset between accordion windows. | `30` |
| `displays` | Per-display `inner` and `outer` sides. A rule with `id` matches the display UUID that `nimble snapshot` reports; otherwise `name` matches the display name, ignoring case. An `id` match wins. Sides a rule leaves out keep `outer`. | None |
| `float` | Apps whose windows are never tiled, by exact `bundleId` or by `appName`, ignoring case. | None |

The visible area excludes the menu bar and Dock. Outer gaps on one axis never take more than half of it, so large overrides shrink in proportion on a small display. If Nimble cannot read the tiling settings, it reports the error in `tilingError`. Tiling, commands and shortcuts keep using the last readable settings until the file is fixed. On first start they use the defaults.

Version 1 emits newline-delimited JSON. Each record includes the host state, a revision, capabilities, permission, requested state and current ownership. The snapshot includes `paused`, the number of `tiledWindows`, any `tilingError`, the focused bundle ID on macOS, display IDs and work areas where available, and an empty desk list. `capabilities.tiling` is true on macOS. A null value means the information is unavailable. Nimble samples the desktop once per second. Revisions increase within one process lifetime. Slow subscribers can skip intermediate revisions because every message carries the full state. On disconnect, reconnect and replace your state with the first snapshot, even if its revision is lower.

A stopped host, refused request or lost subscription produces a non-zero exit status. Start the desktop app to establish a new session. The Unix endpoint lives in a private directory at `~/.nimble-ipc/v1.sock`. A client sends a single newline-terminated request such as `{"version":1,"command":"snapshot"}`.

## Window commands and shortcuts

Run `nimble enable` before using window commands. Each command acts on the focused eligible window and its display. Put the following object at `namespaces.tiling.shortcuts` in your existing `nimble.json` to use the Alt-J/K/I/L layout on macOS.

```json
{
  "direct": {
    "Alt+J": "focus left", "Alt+K": "focus down",
    "Alt+I": "focus up", "Alt+L": "focus right",
    "Alt+Shift+J": "move left", "Alt+Shift+K": "move down",
    "Alt+Shift+I": "move up", "Alt+Shift+L": "move right",
    "Alt+BracketLeft": "previous", "Alt+BracketRight": "next",
    "Alt+Minus": "resize shrink", "Alt+Equal": "resize grow",
    "Alt+0": "balance", "Alt+T": "toggle-layout",
    "Alt+F": "toggle-fullscreen", "Alt+X": "toggle-float",
    "Alt+Shift+Semicolon": "service"
  },
  "service": {
    "ArrowLeft": "join left", "ArrowDown": "join down",
    "ArrowUp": "join up", "ArrowRight": "join right",
    "R": "flatten", "F": "toggle-float", "Backspace": "close-others"
  }
}
```

Direct chords need a modifier. Hold a resize chord to keep adjusting in 50-point steps. Service mode registers its keys until you choose one action or press Escape. The manager releases its keys when paused, disabled or yielding placement. Empty shortcut maps are the default. The example leaves Hyper with Raycast.

Every shortcut value is also a CLI command. In a Leader Key shell action, use the installed link, for example `"$HOME/.local/bin/nimble" focus left`. Keep your existing menu paths and replace their shell commands as follows.

| Leader Key action | Arguments after `nimble` |
| --- | --- |
| Focus or move left, down, up or right | `focus left`, `move down` (each accepts all four directions) |
| Join with the neighbouring window | `join left`, `join down`, `join up`, `join right` |
| Previous or next window in depth-first order, wrapping at either end | `previous`, `next` |
| Shrink or grow the focused tile by 50 points along its split | `resize shrink`, `resize grow` |
| Balance sizes or flatten the display's groups | `balance`, `flatten` |
| Switch the focused group between tiles and accordion | `toggle-layout` |
| Float the window at its original frame, fitted to a connected display, or tile it again | `toggle-float` |
| Fill the display's work area or return to the tile | `toggle-fullscreen` |
| Press the close buttons of all other tiled windows on this display | `close-others` |
| Reread settings and register the direct keys | `reload` |

Nimble checks the file each second while active. Run `nimble reload` for an immediate result. An invalid chord, two names for the same chord or an existing registration produces a diagnostic in `shortcutError` in `nimble status`. Change the chord or release it in the other app, then reload. Escape is reserved in service mode.
