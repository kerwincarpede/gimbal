# Workspace profiles

Use a workspace profile to open the applications, folders and links you need for a project, run its startup commands and restore monitor-aware window layouts.

1. In **Workspace profiles**, choose **New profile** and give it a name.
2. Choose **Add item**, name the item, then use the platform tabs under **Targets** to configure where it opens. A single item can point to different targets on Windows, macOS and Linux. Select **Not available** on platforms where the item does not apply.
3. Under **Window layouts**, capture your connected monitors with **Use connected displays** (or add a display setup manually) and choose **Add placement** to assign each application's window to a display and work-area-relative rectangle.
4. Choose **Save profile**. Use **Edit** to change the profile later or **Delete** to remove it.

Profiles use the configuration folder shown in **Settings**. They are included when you move the folder, import or export a configuration, or open the last good copy. If the folder or file changes while you edit a profile, Gimbal keeps the draft visible so you can copy any changes before reopening the latest version.

## Targets

| Type | What to enter |
| --- | --- |
| **Application** | The bundle ID on macOS, the full executable path or App User Model ID on Windows, or the desktop entry ID on Linux. |
| **Folder** | The path to a folder on that platform. |
| **URL** | A full URL. Gimbal passes it to the system handler, including `raycast://` links and their arguments. |
| **Command** | A program with arguments or a shell script, with an optional working folder and environment. Set a timeout and output limit. Review the command and choose **Trust this command** before running it. |

Gimbal flags profiles with invalid items or layouts. Use **Edit** to correct the problem or remove the profile. Other valid profiles remain available.

Imported settings cannot grant command trust. Gimbal checks the exact command against the local trust store just before it runs. A change to the command needs fresh trust.

## Window layouts

Each profile can store one or more display setups per platform (for example, laptop-only and dual-monitor desk setups):

- **Display setups:** Gimbal identifies displays by stable platform IDs (macOS display UUID, Windows display device ID, or X11 RandR output name). When restoring, an exact match for the connected displays wins first; otherwise Gimbal chooses the uniquely closest saved setup and reports a tie instead of moving arbitrary windows.
- **Window selectors:** Each placement targets one profile **Application** item and an optional exact **Window title**. Leave the title blank for single-window apps; if several windows match, Gimbal reports an ambiguous match and leaves every window untouched.
- **Work-area-relative rectangles:** Placements store percentages (`0–100%` offset, `1–100%` size) relative to each display's usable work area (excluding docks, taskbars and menu bars) and clamp coordinates so windows stay inside the visible work area across DPI and scaling changes.
- **Missing displays:** If a placement's saved display is disconnected, Gimbal falls back to the window's current display (or the primary display if it is off-screen) and reports **Fallback display**.

## Activation and restoring layouts

- Choose **Activate** on a saved profile to open or reuse its items in order and restore the matching window layout. Only one workspace activation or restore can run at a time.
- Choose **Restore layout** on a saved profile with layouts (or a Wayland compositor command) to reposition already-open windows without launching apps or re-running startup commands.
- Gimbal leaves an identifiable running app open and reports **Already running**. For newly launched apps with placements, Gimbal waits up to 4 seconds for the matching window to appear before moving on.
- **Handed to the system** means the launch request was accepted. It can be too early to tell whether the app or resource finished opening.
- Items with no target on this platform and items or placements that fail are reported individually. Gimbal continues through the remaining items and never retries a command on its own.
- A [leader workspace action](leader-keys.md#workspace-actions) activates a profile or restores its layout through the same path, so its progress, cancellation and results appear here too.
- **Cancel activation** lets the current step finish, interrupts any remaining window wait, skips the items still waiting and leaves anything already opened running.

## Platform capabilities and permissions

| Platform | How placement works | Limitations and permissions |
| --- | --- | --- |
| **Windows** | Per-monitor DPI-aware Win32 work areas (`EnumDisplayMonitors`) and non-activating `SetWindowPos` aligned to DWM visible frame bounds. | Minimised, maximised or elevated (UIPI-protected) windows cannot be moved and are reported individually. |
| **macOS** | AppKit `NSScreen.visibleFrame` work areas and macOS Accessibility (`AXUIElement`) window placement. | Requires **System Settings → Privacy & Security → Accessibility** permission. Full-screen, minimised or non-resizable windows are reported individually. |
| **Linux (X11)** | RandR output work areas intersected with `_NET_WORKAREA` and EWMH `_NET_MOVERESIZE_WINDOW` placement. | Needs a local X11 session and an EWMH-capable window manager. Full-screen, minimised or maximised windows are reported individually. |
| **Linux (Wayland)** | Native arbitrary window placement is unavailable and Gimbal never queries XWayland as a fallback. | Gimbal reports Wayland limitations honestly. You can configure an optional **Wayland compositor command** (for example, `swaymsg` or `hyprctl`) and choose **Trust Wayland command**; Gimbal runs it after opening apps and reports that native positions cannot be verified. |

Gimbal operates in the current desktop session only. It does not switch native virtual desktops or Spaces, integrate with AeroSpace or SketchyBar, or manage browser tab groups.
