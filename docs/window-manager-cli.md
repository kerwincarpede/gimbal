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
| `nimble pause` | Brings back any hidden windows and stops automatic placement while keeping ownership. |
| `nimble resume` | Tiles again, putting every window back into its tile. |
| `nimble restore` | Returns each tiled window to where it was before Nimble first tiled it, then releases ownership. |
| `nimble workspace-switch NAME` | Focuses the last eligible window on a named Workspace. Empty Workspaces can be selected. |
| `nimble workspace-next [--no-wrap]`, `nimble workspace-previous [--no-wrap]` | Steps through the configured order. Wraps at either end by default; add `--no-wrap` to stop at the first or last Workspace as a no-op without changing focus, back history, monitor selection or hooks. |
| `nimble workspace-back` | Returns to the previous focused Workspace. Repeat to alternate between two Workspaces. |
| `nimble workspace-send NAME` | Sends the focused window to a Workspace and stays on the current Workspace, focusing its last-focused remaining window. |
| `nimble workspace-send-and-follow NAME` | Sends the focused window to a Workspace and follows it. |
| `nimble workspace-move-all-then-switch NAME` | Sends the current Workspace’s eligible windows together and switches to their destination. |
| `nimble bring-all-back` | Recovers journalled windows and restores session frames, then releases ownership. Also, only while Nimble hasn't hidden a window this session (a journal left from the previous run counts as hidden), brings stranded eligible windows onto a connected display. |
| `nimble bench-switch NAME` | Warmly switches to a saved bench by exact name (case-insensitive, trimmed). |
| `nimble bench-back` | Switches back to the previous bench active in this session. |
| `nimble bench-reapply` | Reapplies the current bench's saved window placements, including Workspace targets on macOS. |
| `nimble toggle-display-awake` | Stops the display sleeping when idle, or lets it sleep again. macOS only; does not need window management or a visible bar. |
| `nimble toggle-nimble` | Shows Nimble's window, or hides it when it is already in front with focus. Does not need window management. |
| `nimble disable` | Brings back any hidden windows, releases ownership and ends a pause. |

On macOS, Nimble turns management on each time it starts, once any hidden windows are back, as long as it has Accessibility access and no other window manager or Bench is running (see [Management when Nimble starts](#management-when-nimble-starts-on-macos)). **Launch** and **Rearrange windows** temporarily take precedence as `workspaceRecipe`. Bench switch and reapply leave tiling running. While another detected tiler runs, Nimble yields ownership. `bench-switch`, `bench-back` and `bench-reapply` run across macOS and Linux (Unix builds) without enabling tiling or requiring window-manager support. Linux hosts expose inspection and report unsupported tiling management. Windows does not host the manager CLI. On Windows and Linux, `nimble toggle-display-awake` reports that it needs macOS and does nothing.

## Command diagnostics

Choose **Settings → About → Open logs folder** to inspect recent window manager command results. The folder is created on first use and lives in this installation's local app data.

- macOS: `~/Library/Application Support/com.kerwincarpede.nimble/logs`
- Linux: `$XDG_DATA_HOME/com.kerwincarpede.nimble/logs` (defaults to `~/.local/share/com.kerwincarpede.nimble/logs`)
- Windows: `%LOCALAPPDATA%\com.kerwincarpede.nimble\logs`. Windows does not host these manager commands.

`commands.jsonl` has one JSON object per line for each window or Workspace command completed by the host, and for changes in key registration status. The host rotates the file before a new line would exceed 1 MiB and keeps the current file plus two backups across restarts. Entries give `time` (Unix epoch milliseconds), `version`, `platform`, `source` (`cli`, `keyboard` or `manager`), `verb` and a fixed `result` code. Legacy `desk-*` spellings appear as `workspace-*`. Codes are `ok`, `refused` or `unavailable` for commands and `idle`, `registered`, `partial` or `failed` for registration. A registration warning is `partial` if some keys are registered and `failed` if none are registered.

The log omits arguments, names, identifiers, output and raw errors. Nimble keeps the files on this computer. To share a file for troubleshooting, review it in the logs folder and attach a copy yourself.

## Management when Nimble starts on macOS

When you open Nimble, or it restarts after an update, it tries to recover any hidden windows first. It then turns management on, as `nimble enable` does, when recovery is clear, it has Accessibility access, and no competing manager or Bench is running. When it stays off, **Settings → General** and `nimble status` (`loginManagementReason`) say why. Once the cause is clear, use `nimble enable` to start managing windows in that session. To stop management in the current session, run `nimble disable`; Nimble turns it on again the next time it starts.

When Nimble starts from its login item, it also needs **Start at login** and **Resume window management at login** in **Settings → General**. The second choice is off by default and saved only in this installation's local app data, not in shared configuration. It works with focus-only Workspaces. With it off, a login launch leaves management off and `loginManagementReason` says so. Nimble checks that its login item actually launched the process; a copied launch argument is not enough.

To stop resuming management at future logins, turn off **Resume window management at login**. You can keep **Start at login** on.

Live login-cycle trials are deferred. Automated checks cover local preference storage, the launch marker, login-job process identity and startup ownership guards. Settings captures use a fake backend; a real login session has not yet been verified.

<a id="persistent-desks-on-macos"></a>

## Persistent Workspaces on macOS

Add **Code** in **Workspaces**, run `nimble enable`, then run `nimble workspace-switch Code`. A Workspace stays in the list when empty. Each Workspace keeps its own tiling layout and its last-focused window, and each display shows one selected Workspace. Only the selected Workspace's tiled windows are laid out; floating windows (from `[[float]]` rules or `toggle-float`) belong to their Workspace without joining its tile layout and keep their last hand-moved frame, including secondary windows. Switching Workspaces tiles the new Workspace's tiled windows on its display, brings the Workspace's windows to the front and focuses its last-focused window. Windows on other Workspaces, floating windows included, are hidden until you switch back to them. When tiling is active, new managed windows open on the display that had window focus and join the Workspace shown there. Clicking a member window makes its Workspace current. Each display keeps its own selected Workspace when you switch on another display. Switching Workspaces runs no bench items and opens no apps unless you add `enter` or `leave` actions to that Workspace.

`nimble workspace-send NAME` moves the focused window to another Workspace without switching to it, brings the current Workspace's remaining windows back to the front and focuses the most recently focused of them. `nimble workspace-send-and-follow NAME` does the same and then switches to that Workspace. `nimble workspace-move-all-then-switch NAME` moves every eligible window of the current Workspace — including tiled, floating and excluded windows — and switches to their destination. Tiled windows join the end of the destination's layout; floating windows stay floating with their size and position fitted into the destination display's work area.

A Workspace falls back to the primary display when its preferred display is absent. Sending a window across displays keeps it inside the destination work area. If the window does not reach that display, the send is undone and reported. An app that declines focus never undoes a switch or send; the Workspace stays selected. When displays change, Nimble rehomes the managed windows of a Workspace whose display changed, including windows that were minimised at the time, once they reappear. Workspaces keep their windows and layouts when their display is unplugged. The display they fall back to keeps the Workspace it showed, so their windows are not tiled there until you select their Workspace on it, and then they use its area. When the display returns, each Workspace goes back to it with its layout. Only the configured overlay (`overlay`) follows the focused Workspace across displays without belonging to a Workspace or taking focus. `nimble pause` suspends automatic placement while you use the Workspace commands.

Use **Workspaces** to add or rename a Workspace, reorder it, choose a colour and assign a preferred display. **On this Mac** sets a display override for that computer. A rename carries direct and service shortcuts, Bench targets and display overrides. Review any listed shell commands by hand. Removing a Workspace requires a destination while others remain. Removing the last leaves each display with its own tiling group.

New installs start empty. For a configuration from an older release that has no Workspace list, Nimble writes the seven Workspaces that release used to `tiling.toml` with their display preferences and overlay. If it can't write them yet, for example while `tiling.toml` has a mistake, Nimble keeps using them and **Workspaces** explains why. You can remove them in the app or set `named = []` under `[workspaces]` (or legacy `[desks]`) in the file. Review any old bindings and Bench targets if you remove them by hand.

You can also set names, order, display and the overlay app in `~/.config/nimble/tiling.toml`.

```toml
[workspaces]
overlay = "OpenWhispr"

[[workspaces.named]]
name = "Code"
display = "HISENSE"

[[workspaces.named]]
name = "Notes"
display = "built-in"
```

Use a display UUID from `nimble snapshot`, a display name, part of a display name, or `built-in`. An exact name, ignoring case, wins. Otherwise part of a name, such as `"U2720"`, picks the one connected display whose name contains it, ignoring case. A part that more than one connected display contains matches none, and the Workspace prefers the primary display. A Workspace can also name its display in `settings.toml`, for example `workspaceDisplays = { Code = "DELL U2720Q" }`, which wins over the Workspace's own `display`. Omit `display` to prefer the primary display. The overlay matches an app name or bundle ID. Set it to an empty string to turn following off. Invalid Workspace settings leave the last valid list in use and appear in `workspaceError`.

<a id="desk-mode-and-recovery"></a>

### Hiding and recovery

While Nimble manages windows, switching Workspaces hides the other Workspaces' windows. There is no setting for this. Nimble hides eligible windows on inactive Workspaces in the bottom-right corner of their Workspace's display, as AeroSpace does, and restores them when you select their Workspace. macOS keeps a sliver of each hidden window on screen. When another display touches that corner, windows hide in the bottom-left corner instead. If other displays touch both corners, Nimble uses the less-blocked one and `workspaceFallbackReason` says a sliver of a hidden window may show. A mirrored or inactive display is skipped, and `workspaceFallbackReason` names it; Nimble never shows every Workspace's windows because one display can't hide. Floating windows (from `[[float]]` rules or `toggle-float`) belong to their Workspace: they hide and return with it, to their last hand-moved frame. Only the configured overlay (`overlay`) and windows Nimble cannot manage remain visible across Workspaces. Windows of apps that give them no Accessibility identifier, such as Chromium and Electron apps, hide too: Nimble finds them again by their window number in the original app process. Minimised or native-fullscreen windows are left alone.

If Nimble cannot verify an outgoing window’s identity before hiding it, `nimble workspace-switch` still selects the destination and exits 0. That window stays where it is, with no recovery entry; verified siblings still hide and return. `workspaceFallbackReason` names each skipped app and window number (or tracked window ID). Switch again to retry without resetting management. This exception does not apply to a send, a pending return or a failed move.

Run `nimble status` to see `workspaceMode` and any `workspaceFallbackReason`. `workspaceMode` is `isolated` while Nimble manages windows and `focus` when it doesn't. If a window on an inactive Workspace returns to view, such as after you unminimise it or resume management, `workspaceFallbackReason` says so until you switch Workspaces or the window is no longer visible. While `workspaceMode` is `recoveryPending`, Nimble waits for hidden windows to return before it places windows again. A leftover `mode` key under `[workspaces]` is ignored.

If a switch or send fails while hiding windows, `workspaceFallbackReason` reports why. Once recovery is clear, the next switch or send tries hiding again.

Choose **Bring all windows back** from the menu bar or the **More** menu in **Workspaces**, or run `nimble bring-all-back`, to recover windows even with management off. Before it hides a window, Nimble saves the original frames in local app data. A restart, display change or return of Accessibility access lets Nimble retry a pending recovery. If the original display is gone, the restored frame fits on a connected display. Nimble confirms the window's identity and reads back its frame before removing it from the journal. If you revoked access, restore it in **System Settings → Privacy & Security → Accessibility**. Any outstanding error appears in `recoveryError`.

Nimble also attempts recovery on normal quit. Only while Nimble hasn't hidden a window this session (a journal left from the previous run counts as hidden), **Bring all windows back** can bring eligible windows whose centres lie outside all connected work areas back into view. The [prototype recovery results](desk-recovery.md) cover the disposable fixtures. Use the [macOS cutover test sheet](daily-driver-cutover.md) to verify recovery on an installed release.

## Bench Workspace targets

In `benches.toml`, a slot's optional `workspace` names a Workspace from `[workspaces]` in `tiling.toml`. A bench's optional `landingWorkspace` names the Workspace to select after switching. The names are case-sensitive. See [Workspace targets on macOS](workspaces.md#workspace-targets-on-macos).

On macOS with active, unpaused management, `bench-switch` and `bench-back` send only newly launched slot windows to their Workspace's monitor and tiling layout. Open windows keep their Workspace and position. `bench-reapply` sends every uniquely matched open slot, launching nothing and leaving the landing selection alone. A send uses the slot's PID and Accessibility element, not whichever window happens to have focus. Routed floating windows stay floating and keep their size fitted to the target display; saved percentage rectangles do not override routing.

Only the latest switch selects `landingWorkspace` and focuses that Workspace's last-focused eligible window. Late windows from a superseded switch still join their Workspaces without being raised or focused. Switching without `landingWorkspace` retains the usual bench-window focus behaviour.

If management is disabled, paused, conflicted or missing permission, or a Workspace is unknown, Nimble leaves membership unchanged and tries the saved per-monitor placement instead, reporting why the target was unavailable in bench progress and activity. Missing Accessibility permission can prevent even that fallback. Windows and Linux keep their existing per-monitor or Wayland behaviour and report unsupported Workspace targets. Bench commands never enable management on their own.

## Tiling on macOS

While Nimble owns placement and is not paused, it tiles the visible windows of every display once per second:

- **Eligible windows** are standard windows of regular, unhidden apps that are not minimised, not full screen, not matched by `[[exclude]]`, and allow Accessibility to move and resize them. Sheets, dialogs, panels, overlays, excluded apps and Nimble's own windows are left alone.
- **Identity** lasts while the app runs and comes from the Accessibility element, never the title, so windows that share a title keep separate tiles. A window that is hidden, minimised or full screen for a while leaves its tile and rejoins the end of the layout when it returns.
- **Layout.** Each Workspace has its own root, laid out on its display; only each display's selected Workspace is tiled. A display with no Workspace configured for it has a root of its own. It lays windows side by side on a landscape area and stacks them on a portrait one. New windows join the end of the root with an equal share. When a window closes, single-window groups collapse and groups running the same way as their parent merge into it. With `"layout": "accordion"`, windows overlap, each offset by the accordion padding, laid out around the focused window as in AeroSpace: the windows just before and after it peek out by twice the padding, and the layout follows focus.
- **Reflow** touches only the displays whose windows, visible area or gaps changed, and moves only windows whose tile changed. Changing `float` or `layout` lays every display out again.
- **Resizing by hand.** Drag an edge or corner a tile shares with a neighbour and Nimble keeps the new split: the weights of the tiles either side of the edge change, in whichever group owns the edge, so nested groups work. It settles about a quarter of a second after you let go. A corner moves both of its edges. An edge on the outside of the layout, and any edge of an accordion, tiles back. A neighbour never shrinks below the size its app needs, so the edge stops where the neighbour has nothing left to give; when an app turns out to need more than its tile, its neighbour gives way once. Any edge of a window in an accordion tiles back. `balance` evens the sizes out again.
- **Dragging to swap or insert.** Drag a tiled window over another tile and a rounded accent zone shows where it would go. The middle of the tile swaps the two windows; an edge inserts the dragged window to the left or right of the tile, above it, or below it. Inserting goes into the tile's own group; across the group's direction it wraps both windows in a new group, as `join` does, and an accordion takes the window in order. It works across displays too, and the dropped window keeps focus. Drop on no tile, or on a floating or excluded window, and the window goes back into its tile; one dropped on another display's empty space joins that display's layout, as under Manual moves. Dropping settles about 200 ms after you let go.
- **Manual moves.** Nimble waits until the mouse button is up and a moved window has stayed put for about a tenth of a second. When dragging a tile, the pointer at release decides which display gets the window, even if the frame still straddles the boundary. A tiled window dropped on another display joins the Workspace selected there and its layout; one dropped on its own display with no tile under the pointer goes back into its tile once. A floating window keeps its last hand-moved frame and, when dropped on another display, joins the Workspace selected there while staying floating. A window that comes to rest short of its tile, such as one whose size changed while crossing displays, is asked twice more. If it still refuses, as one with a larger minimum size does, it is left there.
- **Displays.** When a display is removed, its Workspaces keep their layouts as described in [Persistent Workspaces on macOS](#persistent-workspaces-on-macos). The windows of a display without Workspaces join the display they now sit on, or the primary display.
- **Permission loss.** If Accessibility access is revoked, Nimble moves nothing and reports `permissionRequired`. When access returns, it places every window again.
- **Focus.** Automatic tiling preserves focus. Window focus commands explicitly raise the selected window.

Each Accessibility request to an app or window times out after 100 ms, and a read of the desktop stops starting new windows after 500 ms; an app that does not answer in time keeps its last known windows. `nimble restore` returns windows to the frame they had when Nimble first saw them, even if they were hidden or minimised in between.

### Settings

Tiling reads the top of `~/.config/nimble/tiling.toml` on every tick without rewriting any file, so edits apply within a second. All fields are optional; gaps are in points.

```toml
version = 1
inner = { horizontal = 8, vertical = 12 }
outer = 10
layout = "tiles"
accordionPadding = 30

[animation]
retile = true
duration = 180
easing = "ease-out"

[[displays]]
name = "HISENSE"
inner = { vertical = 16 }
outer = { top = 50 }

[[displays]]
name = "SAMSUNG"
outer = { top = 680, bottom = 120 }

[[displays]]
id = "37D8832A-2D66-02CA-B9F7-8F30A301B230"
inner = 4

[[float]]
bundleId = "com.apple.systempreferences"

[[float]]
appName = "Calculator"

[[exclude]]
bundleId = "com.grabit.app"
label = "Grab-it"

[[exclude]]
bundleId = "com.grabit.helper"
label = "Grab-it"

[[exclude]]
platform = "windows"
exe = "GrabIt.exe"

[[exclude]]
platform = "linux"
desktopId = "org.example.GrabIt"
```

| Field | Meaning | Default |
| --- | --- | --- |
| `inner` | Gap between tiles in points. Use one number for both axes, or set `horizontal` for side-by-side tiles and `vertical` for stacked tiles. An omitted global axis uses 8 points. | `8` |
| `outer` | Gap between tiles and the edge of the visible area: one number, or `top`, `bottom`, `left` and `right`. | `10` |
| `layout` | `tiles` or `accordion` for each Workspace's root. | `tiles` |
| `accordionPadding` | Offset between overlapping accordion windows. Tile groups inside an accordion use the inner gaps. | `30` |
| `animation` | The `[animation]` table: `retile` glides windows to their tiles on macOS when the layout changes, `duration` is the glide in milliseconds (0 to 500; 0 turns it off), and `easing` is `ease-out`, `ease-in-out` or `linear`. Off by default. See [Retile animation](#retile-animation). | `retile = false`, `duration = 180`, `easing = "ease-out"` |
| `displays` | Per-display `inner` gaps and `outer` edges. A rule with `id` matches the display UUID that `nimble snapshot` reports. A rule without `id` matches the display `name`, ignoring case, or a part of the name that exactly one connected display contains. An `id` match wins. Each omitted axis or edge uses the corresponding global value. | None |
| `float` | Apps whose windows float on their Workspace instead of tiling (**Float on its Workspace**). Rules match one platform by exact identity: `bundleId` or `appName` (ignoring case) on macOS, `exe` (full path or bare `.exe` name) or `aumid` on Windows, or `desktopId` / `wmClass` on Linux X11, with optional `platform` (`macos`, `windows`, `linux`). | None |
| `exclude` | Apps excluded from automatic placement (**Exclude from management**), including tiling, Capture and Benches, using the same single-platform exact identities as `float`. `[[exclude]]` wins over `[[float]]`, `[workspaces].overlay` and `toggle-float`. Removing a rule restores the default (**Use Workspace layout**). A rule that can't be read, has no ID or an empty ID, or uses fields from more than one platform matches nothing; the other rules and settings keep working. | None |
| `label` | In a `float` or `exclude` rule, the name **App rules** shows for the app. Rules with the same label and table show as one app with several IDs, such as an app and its helper. It never matches windows. | The installed app's name, or the ID |

### Retile animation

With `[animation] retile = true`, windows glide to their new tiles when you change the layout (a window opens or closes, a layout command, a hand resize or drop), at up to 60 frames a second. A window that moves again mid-glide turns from where it is, without jumping.

- **Same result.** The last frame of every glide is exactly the frame an instant retile sets, so the final layout matches animation off. Focus and keys never wait for a glide.
- **No glide.** The window jumps to its tile when an app is too slow to follow, and nothing glides while macOS has **Reduce motion** on. Switching Workspaces, hiding and recovery never animate.
- **Taking hold.** Pressing the mouse button during a glide jumps every gliding window to its tile, so a window you press on is already at its exact tile frame and size. Dragging, dropping and resizing then work as they do with animation off. A glide that is refused at its tile goes through the usual retry and minimum-size handling.
- **Limits.** `duration` stays within 0 to 500 ms. The default is 180 ms with `ease-out`.

**Workspaces → Setup → Layout and animation** has an **Animation** card with the same three settings. Animation only affects macOS, the one platform that tiles.

### App rules

**Workspaces › Setup › App rules** edits `[[float]]` and `[[exclude]]` for you. **Add rule** offers the app you used last before switching to Nimble (on macOS), a search of installed apps that shows each app's rule, and a field for a bundle ID or app name (an `.exe` or AUMID on Windows, a desktop entry ID or window class on Linux) when an app isn't found. It offers **Float on its Workspace** and **Exclude from management**. Choosing an app that already has a rule opens that rule to change instead of adding a second one. Each rule's button changes it in place; **Use Workspace layout** removes the rule. A row can cover more IDs, added or removed under the rule.

On macOS, a rule with no label or a label equal to its own bundle ID shows the installed app's name when Nimble can find it, including apps outside the picker. If the bundle ID can't be resolved, the row keeps its original label, app name or ID. Custom labels and shared groups keep their names. Showing an installed name leaves the saved rule as written.

App rules saves to `tiling.toml` only if nothing else changed it since the list was read, and keeps the rest of the file, comments included, as written. When `tiling.toml` can't be read, the list shows the rules from its last good copy and can't be changed until the file is fixed. Rules for other platforms' apps are kept and shown when you use Nimble there. Rules that match nothing are listed with the reason. An excluded app with hidden windows shows **Releasing** until every window is back in view, or **Not released yet** with the reason, **Try again** and **Bring all windows back**. The overlay card chooses the overlay app, or turns it off.

### App placement exclusions and recovery

An eligible excluded window joins its display's selected Workspace. It takes part in Workspace selection, focus history and switch-time raising. Use `workspace-send`, `workspace-send-and-follow` or `workspace-move-all-then-switch` to move it explicitly. Across displays Nimble fits its floating frame into the destination work area, keeping its size and relative position where possible. A send on the same display keeps its frame.

Nimble skips excluded windows in tiling, parking, overlay following, hotplug moves, stranded-window sweeps, Capture and automatic Bench placement. Layout commands such as `toggle-float` refuse when an excluded window has focus. Focus highlight rules (`highlight.ignore`) stay separate from `[[exclude]]`.

**Previously hidden windows.** If an app already has windows hidden on an inactive Workspace when you exclude it, Nimble brings them back. Each hidden window moves to its last frame on its Workspace or to its original frame fitted onto a connected display. A window you have already moved into view stays where it is. Nimble checks twice that the window is in view and removes it from the recovery journal. Unrelated hidden windows stay parked.

If a window can't come back (for example, it is minimised or protected, the displays are changing, or Accessibility permission is missing), Nimble keeps its journal entry and `nimble status` reports `recoveryPending`, with the window in `pendingExclusionReleases` as `blocked` and the reason. Until it comes back, Nimble stops tiling and refuses Workspace commands, so nothing is placed on a guess. It tries again when the exclude rules or displays change, every 30 seconds, or when App rules asks it to (**Try again**). **Bring all windows back** returns every parked window and releases ownership. Mandatory journal recovery (`nimble bring-all-back`, crash replay and recovery on quit) is never suppressed by `[[exclude]]`.

If `tiling.toml` can't be read, Nimble keeps the rules it last read from the file, and `tilingError` names the mistake. If it hasn't read the file since it started, it uses the file's last good copy, rules included, and `tilingError` says so. With neither, it places no windows and refuses Workspace commands until you fix the file. A Bench run that can read neither file nor copy treats no app as excluded.

`inner = 8` gives both axes an 8-point gap. Ordinary settings saves keep the existing numeric or table form unless you change it.

The Workspace bar on each display reserves room before Nimble applies gaps. **Workspaces → Setup → Spacing** shows that reservation in the preview without adding it to the configured gap values. The preview draws the display you choose in the current layout: three tiles, or three overlapping Accordion windows offset by the accordion offset. In Accordion the gaps between windows apply only to tile groups inside it, and the screen says so. A value saves when you press Enter, leave the field, or stop changing it for 0.6 seconds, so the stepper arrows save too. **Same both ways** and **Same on every side** write one number; turn them off to set each axis or edge. **Each display** lists the connected displays with the spacing in effect on each. Turn on **Own spacing** for a display to add its `[[displays]]` rule, then fill only the values it changes, saved as inline tables such as `inner = { vertical = 16 }`; an empty value shows the shared value in grey and follows it. Turning it off removes the rule. A rule for a display that isn't connected is listed as **Not connected · kept for when it is**, with **Remove**. Nimble's own window isn't tiled, so it doesn't move when the gaps change. **Layout and animation** sets `layout` and `[animation]`.

The visible area excludes the menu bar and Dock. Outer gaps on one axis never take more than half of it, so large overrides shrink in proportion on a small display. If Nimble cannot read the tiling settings, it reports the error in `tilingError`. Tiling, commands and shortcuts keep using the last readable settings until the file is fixed. On first start they use the defaults.

Version 1 emits newline-delimited JSON. Each record includes the host state, a revision, capabilities, permission, requested state and current ownership. The snapshot includes `paused`, the number of `tiledWindows`, any `tilingError`, display IDs and work areas where available, and the configured Workspaces on macOS. Each Workspace includes its name, resolved `displayId`, zero-based `appKitScreenIndex`, active and focused flags, and the session ID of its last focused window. A missing display produces null display and index values. Display topology changes refresh subscribers. A failed recovery is reported in `recoveryError`. `capabilities.tiling` is true on macOS. A null value means the information is unavailable. Nimble samples the desktop once per second, and on macOS also as soon as another app or window takes focus. Revisions increase within one process lifetime. Slow subscribers can skip intermediate revisions because every message carries the full state. On disconnect, reconnect and replace your state with the first snapshot, even if its revision is lower.

`focusedApp` continues to report the frontmost app's bundle ID on macOS, including when that app has no focused window. Read `focusedWindowAppName` for the focused window owner's localised name and `focusedWindowBundleId` for its bundle ID. Floating and unmanaged windows can supply both fields. Both are null when Accessibility cannot confirm a focused window or live window focus is unsupported. If an app lacks a name or bundle ID, that field alone is null. While Nimble manages windows, both fields are also null if the window is parked or belongs to another Workspace. For example, selecting an empty Workspace clears the app label when macOS leaves focus on a window on the previous Workspace. `lastFocusedWindow` records Workspace history.

The v1 names `desks`, `capabilities.desks`, `deskMode`, `deskRequestedMode`, `deskFallbackReason` and `deskError` still carry the same values as their Workspace equivalents.

A stopped host, refused request or lost subscription produces a non-zero exit status. Start the desktop app to establish a new session. The Unix endpoint lives in a private directory at `~/.nimble-ipc/v1.sock`. A client sends a single newline-terminated request such as `{"version":1,"command":"snapshot"}`.

### SketchyBar

Run one long-lived `nimble subscribe` process for the whole bar under its supervisor. Feed each line to your bar updater and rebuild from that full snapshot. For example, this command selects the fields an updater can use:

```sh
nimble subscribe | jq --unbuffered -c '{workspaces, displays, focusedWindowAppName, focusedWindowBundleId}'
```

- Group Workspaces by their resolved `displayId` UUID. Resolve the current screen positions from each snapshot. `appKitScreenIndex` is the zero-based index in the current AppKit screen list and can change when displays are rearranged or reconnected. Check how your bar maps its screen numbers to AppKit.
- Highlight the Workspace whose `focused` flag is true. Each display can also have its own `active` Workspace. Use `focusedWindowAppName` for the app label and clear the label when it is null.
- The stream sends initial state, updates when focus, display topology or Workspace configuration changes, and a heartbeat every 30 seconds of inactivity. Nimble checks the desktop once a second and also listens for macOS focus changes. Each record carries the full state, so a slow consumer can skip revisions.
- On exit or a broken connection, clear your live indicators and let the supervisor reconnect with a delay. Replace the bar's state with the first snapshot from each connection. Revisions increase within a single Nimble process and reset when Nimble restarts.

## Window commands and shortcuts

Run `nimble enable` before using window commands. Each command acts on the focused eligible window and the other windows of its Workspace's layout. Windows of other Workspaces on the same display are left alone. Add the following tables to `~/.config/nimble/tiling.toml` to use the Alt-J/K/I/L layout on macOS.

```toml
[shortcuts.direct]
"Alt+J" = "focus left"
"Alt+K" = "focus down"
"Alt+I" = "focus up"
"Alt+L" = "focus right"
"Alt+Shift+J" = "move left"
"Alt+Shift+K" = "move down"
"Alt+Shift+I" = "move up"
"Alt+Shift+L" = "move right"
"Alt+BracketLeft" = "previous"
"Alt+BracketRight" = "next"
"Alt+Minus" = "resize shrink"
"Alt+Equal" = "resize grow"
"Alt+0" = "balance"
"Alt+T" = "toggle-layout"
"Alt+F" = "toggle-fullscreen"
"Alt+X" = "toggle-float"
"Alt+B" = "bar-focus"
"Alt+C" = "toggle-display-awake"
"Alt+Shift+Semicolon" = "service"

[shortcuts.service]
ArrowLeft = "join left"
ArrowDown = "join down"
ArrowUp = "join up"
ArrowRight = "join right"
R = "flatten"
F = "toggle-float"
Backspace = "close-others"
```

<a id="desk-and-command-keys"></a>

### Workspace and command keys

A direct shortcut can also run a Workspace command or a shell command. Write a Workspace command as you would type it after `nimble`, with the Workspace name after a space when the command needs one:

```toml
[shortcuts.direct]
"Alt+1" = "workspace-switch 1"
"Alt+2" = "workspace-switch 2"
"Alt+Shift+1" = "workspace-send 1"
"Alt+Shift+2" = "workspace-send-and-follow 2"
"Alt+Tab" = "workspace-back"
"Alt+Comma" = "workspace-previous --no-wrap"
"Alt+Period" = "workspace-next --no-wrap"
"Alt+Enter" = { run = "open -a Terminal" }
```

**Workspaces → Setup → Keys** records each Workspace's `workspace-switch` and `workspace-send-and-follow` keys, the previous, next and back keys, and under **Windows** the window keys: focus, move and join in each direction, the previous and next window, shrink, grow, even out sizes (`balance`), **Tiles or Accordion** (`toggle-layout`), **Float or tile** (`toggle-float`), **Fill the display** (`toggle-fullscreen`), `flatten`, `close-others`, **Focus the Workspace bar** (`bar-focus`), **Keep the display awake** (`toggle-display-awake`) and **Show or hide Nimble** (`toggle-nimble`). Click a key and press the chord; Esc cancels, Backspace clears it and a click elsewhere stops listening. The recorder takes keys from the whole window, so it works where a click doesn't focus the key. **Use the suggested keys…** opens a dialog listing what it would add to empty cells, and any it skips with the reason: ⌥ and ⌥ ⇧ plus each Workspace's number (up to 9), ⌥ , ⌥ . ⌥ Tab, and for windows ⌥ H J K L to focus, ⌥ ⇧ H J K L to move, ⌥ [ ⌥ ] for the previous and next window, ⌥ - ⌥ = to resize, ⌥ ⇧ = to even out sizes, ⌥ / for **Tiles or Accordion**, ⌥ ⇧ Space to float, ⌥ ⇧ F to fill the display, ⌥ B to focus the Workspace bar and `⌥ C` to keep the display awake. **Add** saves them. **Match digit keys to the order** renumbers digit keys after you reorder Workspaces. **Clear Workspace keys** removes the Workspace keys and leaves window keys. A chord another Nimble key uses is named, and moves only when you choose **Use it here**. Chords the system keeps and Leader Cut keys are refused. While a key is being recorded, Nimble's own keys let go so the chord reaches the recorder; the recorder stops after 14 seconds without a key. A chord another app holds is marked **Another app holds this key**: Nimble skips it, keeps every other key working and tries it again every 10 seconds. **At the ends** sets `--no-wrap` on both previous and next. New commands use the `workspace-` or `desk-` spelling the file already uses, and every other key, including service mode keys, is left as it is.

Every Workspace command in [Persistent Workspaces on macOS](#persistent-workspaces-on-macos) works this way, and in `[shortcuts.service]` too. `workspace-switch`, `workspace-send`, `workspace-send-and-follow` and `workspace-move-all-then-switch` need a Workspace name; `workspace-previous` and `workspace-next` accept an optional `--no-wrap`; `workspace-back` takes no arguments. Using `--no-wrap` on direct comma and period bindings stops at the first or last Workspace, while omitting it (for example in a Leader Cuts or Leader Key shell command) keeps wrapping around. A command refusal, such as an unknown Workspace, exits with status 1 and prints its reason to stderr. When a key runs the command, **Workspaces** shows the reason and `nimble status` reports it as `keyActionError` until the next successful key action.

`{ run = "..." }` runs a shell command once each time you press the key, as a leader key's `run` does: with `sh -c` and with Homebrew's and other package managers' folders added to `PATH`. Your other keys keep working while it runs. If the command's shell is still running after 60 seconds, Nimble stops it and the processes in its process group, so use a command that returns quickly: `open -a Alacritty` rather than `alacritty`. Nimble writes a failure to its own standard error. Command keys work only in `[shortcuts.direct]`.

Direct chords need a modifier. Hold a resize chord to keep adjusting in 50-point steps. Service mode registers its keys until you choose one action or press Escape. The manager releases its keys when paused, disabled or yielding placement, apart from `toggle-nimble` keys. Empty shortcut maps are the default. The example leaves Hyper with Raycast.

<a id="show-or-hide-nimble"></a>

### Show or hide Nimble

On macOS, `` ⌥ ` `` shows Nimble's window, or hides it when it is already in front with focus and hands focus back to the app you used before. The key works whether or not Nimble manages windows, and lets go only while **Workspaces → Setup → Keys** records a key. To use another key, bind `toggle-nimble` yourself; binding it to any key, or in `[shortcuts.service]`, replaces `` ⌥ ` ``. Giving `Alt+Backquote` to another command also turns the built-in key off. **Workspaces → Setup → Keys** shows the key under **Show or hide Nimble** and asks before another command takes it.

```toml
[shortcuts.direct]
"Alt+Shift+N" = "toggle-nimble"
```

Nimble's own window always floats: the tiler leaves it out of every layout and Workspace. Each time it is shown, after you move, resize or zoom it, and when a display's tiling area changes, Nimble keeps the window inside the tiling area of the display it is on: below the Workspace bar and inside the outer gaps. It first opens in the middle of that area, at most 80% of its width and 85% of its height. After that, a window that fits keeps its size and moves only as far as it must, and a zoomed window, or one larger than the area, is resized to the area. A window in full screen is left alone.

Every shortcut value is also a CLI command. In a Leader Key shell action, use the installed link, for example `"$HOME/.local/bin/nimble" focus left`. Keep your existing menu paths and replace their shell commands as follows.

| Leader Key action | Arguments after `nimble` |
| --- | --- |
| Focus or move left, down, up or right | `focus left`, `move down` (each accepts all four directions) |
| Join with the neighbouring window | `join left`, `join down`, `join up`, `join right` |
| Previous or next window in depth-first order, wrapping at either end | `previous`, `next` |
| Previous or next Workspace in configured order, wrapping at either end (add `--no-wrap` to stop at the ends) | `workspace-previous`, `workspace-next` |
| Shrink or grow the focused tile by 50 points along its split | `resize shrink`, `resize grow` |
| Balance sizes or flatten the Workspace's groups | `balance`, `flatten` |
| Switch the focused group between tiles and accordion | `toggle-layout` |
| Float the window at its last floating frame, fitted to its display, or tile it again beside the window it sat next to | `toggle-float` |
| Fill the display inside its edge gaps, as AeroSpace's `fullscreen` does, or return to the tile | `toggle-fullscreen` |
| Press the close buttons of the other tiled windows of this Workspace on this display (floating windows are left alone) | `close-others` |
| Give the keyboard to the Workspace bar on the display with the focused window (see [Workspace bar](workspace-bar.md#keyboard)) | `bar-focus` |
| Keep the display awake or let it sleep again (see [Workspace bar](workspace-bar.md#keep-the-display-awake)) | `toggle-display-awake` |
| Show Nimble's window, or hide it when it has focus (see [Show or hide Nimble](#show-or-hide-nimble)) | `toggle-nimble` |
| Reread settings and register the direct keys | `reload` |

Nimble checks the file each second while active. Run `nimble reload` for an immediate result. Like the window commands, Workspace and command keys are registered only while Nimble manages windows and is not paused. Keys bound to `toggle-nimble` stay registered either way. `shortcutError` in `nimble status` reports registration problems, such as an invalid chord, two names for the same chord or a chord another app holds. If reload fails because of invalid shortcut settings, fix the file. Nimble clears that warning on its next check of the corrected file.

A service registration warning stays visible when Nimble restores the regular keys. Fix the service chord or release it in the other app, then enter service mode again to retry. Escape is reserved in service mode.

## Hooks

Hooks run a shell command of yours when the focused Workspace or window changes, for example to update a SketchyBar item. Add them to `~/.config/nimble/tiling.toml`:

```toml
[hooks]
workspaceChanged = 'sketchybar --trigger aerospace_workspace_change FOCUSED_WORKSPACE="$NIMBLE_FOCUSED_WORKSPACE"'
focusChanged = 'sketchybar --trigger front_app_switched INFO="$NIMBLE_FOCUSED_APP"'
```

You can also set them up in **Workspaces → Setup → Events**. A command saves when you press Enter or leave the field, and the variables below are buttons that insert them. **Run now**, on macOS, runs the saved command once with the Workspace and app the hooks last saw, empty while Nimble isn't managing windows. It waits for a run of the same hook that is under way, and a command you have just saved runs once, not twice. Each card shows the last run's exit code and, when it failed, the first line of its standard error. Saving keeps whichever spelling the file uses, `workspaceChanged` or `deskChanged`.

| Hook | Runs when |
| --- | --- |
| `workspaceChanged` | Another Workspace becomes the focused Workspace. |
| `focusChanged` | Another window or app takes focus. |

Each hook runs with these environment variables.

| Variable | Value |
| --- | --- |
| `NIMBLE_FOCUSED_WORKSPACE` | The name of the focused Workspace. |
| `NIMBLE_PREVIOUS_WORKSPACE` | The Workspace focused before the latest Workspace change, or empty before the first one. |
| `NIMBLE_FOCUSED_DESK`, `NIMBLE_PREVIOUS_DESK` | The same values as the corresponding Workspace variables. |
| `NIMBLE_FOCUSED_APP` | The focused app's name, or empty when Nimble does not know it. |
| `NIMBLE_FOCUSED_BUNDLE_ID` | The focused app's bundle ID, or empty. |

Hooks run only while Nimble manages windows, paused or not. While a bench launch, another window manager or missing permission holds placement, hooks wait, then run once for anything that changed. When management starts, both hooks run once, so a status bar shows where you start. Adding or changing a hook runs it once for the current Workspace and focus. A Workspace command runs `workspaceChanged` straight away. On macOS, Nimble also notices another app or window taking focus straight away; other changes are noticed within a second. Hooks run like command keys: with `sh -c`, off the window manager, stopped with their process group if the shell is still running after 60 seconds, and with any failure on Nimble's standard error. A hook runs once at a time. Changes while it runs lead to one more run, with the latest values. Leave a hook out or empty to turn it off. Nimble makes no network request for a hook; only your command can.

### Workspace actions

On macOS, each Workspace can also run ordered `enter` and `leave` actions, set in `~/.config/nimble/tiling.toml`, or from **When you switch to** and **When you leave** in the **Workspaces** inspector:

```toml
[[workspaces.named]]
name = "Mail"
display = "HISENSE"

[[workspaces.named.enter]]
bench = "Inbox zero"

[[workspaces.named.enter]]
command = 'shortcuts run "Focus: Mail"'

[[workspaces.named.enter]]
app = "com.spotify.client"
label = "Spotify"

[[workspaces.named.enter]]
url = "https://mail.example.com"

[[workspaces.named.leave]]
command = 'shortcuts run "Focus: Off"'
```

| Field | Action |
| --- | --- |
| `command` | Runs a shell command with `sh -c`, one at a time, with a 60-second limit and process-group stop. Receives `NIMBLE_WORKSPACE`, `NIMBLE_WORKSPACE_EVENT` (`enter` or `leave`), `NIMBLE_FOCUSED_WORKSPACE` and `NIMBLE_PREVIOUS_WORKSPACE`. |
| `bench` | Warmly switches to a saved Bench by name, opening missing apps and leaving open windows in place. |
| `app` | Opens an app by bundle ID or name. Optional `label` sets the name **Workspaces** shows. |
| `url` | Hands an `http://`, `https://` or `mailto:` URL to the system handler. Other schemes, such as `file:` or `smb:`, are refused. |

Workspace actions run only for a switch you made, once focus settles on the new Workspace for 300 ms, so a quick run of switches runs only the left Workspace's `leave` actions followed by the final Workspace's `enter` actions. Unlike hooks, Workspace actions do not run while management is paused or off, and turning management on does not fire them.

Switches made while actions run never run more actions: not one a command makes with `nimble workspace-switch`, not focus an app moves to another display's Workspace, and not the landing Workspace of a Bench an action switched to, even if that Bench takes longer than the action's 60-second wait. Nimble then carries on from the Workspace in focus. Pausing, turning management off or quitting stops the remaining actions; one already running finishes within its limit.

Actions run top to bottom; one failing action is reported on its row in **Workspaces** and does not stop the rest. Renaming a Workspace carries its actions with it, and removing a Workspace drops them in the same revision-checked save. On Windows and Linux, Workspace actions are kept in `tiling.toml` and shown in **Workspaces**, but they don't run. Every action is one you configured and chose to run by switching; Nimble makes no network request on its own.

## Upgrading an existing configuration

Existing `desk-*` commands still work in scripts, CLI requests and shortcut bindings. Nimble also accepts `[desks]` in `tiling.toml`, `deskChanged` in `[hooks]` and `deskDisplays` in `settings.toml`. Use one spelling for each setting. Ordinary saves and exports keep the spellings already in use. If an existing file has neither spelling, Nimble adds the legacy key so older versions can still read it. New files use the current key.

An existing `workspaces.toml` contains Bench recipes. See [Benches](workspaces.md#bench-configuration) for the filename and target-field aliases.

## Moving from AeroSpace

Nimble yields placement while AeroSpace runs, so quit AeroSpace and remove it from your login items before you run `nimble enable`. Then move your settings from `~/.config/aerospace/aerospace.toml` into `~/.config/nimble/tiling.toml`:

| AeroSpace | Nimble |
| --- | --- |
| `alt-1 = 'workspace 1'` | `"Alt+1" = "workspace-switch 1"` under `[shortcuts.direct]` |
| `alt-shift-1 = 'move-node-to-workspace 1'` | `"Alt+Shift+1" = "workspace-send 1"`, or `"workspace-send-and-follow 1"` to follow the window |
| `alt-tab = 'workspace-back-and-forth'` | `"Alt+Tab" = "workspace-back"` |
| `workspace prev`, `workspace next` | `"workspace-previous"`, `"workspace-next"` (add `--no-wrap` to stop at the first or last Workspace) |
| `alt-h = 'focus left'`, `alt-shift-h = 'move left'` | `"Alt+H" = "focus left"`, `"Alt+Shift+H" = "move left"` |
| `exec-and-forget open -a Terminal` | `"Alt+Enter" = { run = "open -a Terminal" }`. A command whose shell still runs after 60 seconds is stopped, so open apps with `open -a` rather than running their binary. |
| `[workspace-to-monitor-force-assignment]` | `display` on each `[[workspaces.named]]`; part of a display name works, as AeroSpace's patterns do |
| `inner.horizontal` and `inner.vertical` under `[gaps]` | `inner = { horizontal = 8, vertical = 12 }` at the top of `tiling.toml` |
| `outer.top` through `outer.right` and per-monitor gaps | `outer` edges and `[[displays]]` rules for `inner` and `outer` |
| `[[on-window-detected]]` with `layout floating` | `[[float]]` by `bundleId` or `appName` |
| `exec-on-workspace-change` | `workspaceChanged` under `[hooks]`, with `NIMBLE_FOCUSED_WORKSPACE` for `AEROSPACE_FOCUSED_WORKSPACE` and `NIMBLE_PREVIOUS_WORKSPACE` for `AEROSPACE_PREV_WORKSPACE` |
| `on-focus-changed` | `focusChanged` under `[hooks]` |

A SketchyBar workspace script that reads `$FOCUSED_WORKSPACE` from an `aerospace_workspace_change` trigger keeps working: the [Hooks](#hooks) example sends that trigger with `FOCUSED_WORKSPACE` set to the focused Workspace. A script that runs `aerospace list-workspaces` or `aerospace list-windows` can read `nimble status` instead: its `workspaces` list names each Workspace and marks the focused and active ones.

AeroSpace hides the windows of other workspaces in a corner of the display. Nimble does the same whenever it manages windows: inactive Workspaces' windows hide in the bottom-right corner of their display, or bottom-left when another display touches that corner. See [Hiding and recovery](#hiding-and-recovery).
