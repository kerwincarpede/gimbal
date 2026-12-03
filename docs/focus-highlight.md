# Focus highlight

Nimble can mark the window you're typing into, so you can see where your keys go without a separate border tool. It is off until you turn it on in **Focus**, in the toolbar.

## Presets

**Focus** fits on one screen: the switch that turns the highlight on, a live preview, and three tabs beside it. **Presets** is open at first, **Customise** tunes the look, and **When it shows** holds **Signals**, **Hide in full screen**, **Hide while moving** and **Skip these apps**. Focus remembers the tab you last had open.

**Presets** has six presets. Each sets the whole look: style, colour, width, roundness, placement, opacity, blend, dimming and motion. Choose one, then change any part of it under **Customise**; the preview shows the result at once.

| Preset | Style | Width | Opacity | Motion | Colour |
| --- | --- | --- | --- | --- | --- |
| **Frame** (the default) | frame | 2 px | 100% | jump | accent |
| **Aura** | aura | 4 px | 65% | jump | accent |
| **Spotlight** | frame, other windows dimmed 45% | 1 px | 60% | jump | accent |
| **Corners** | corners | 3 px | 100% | jump | Workspace |
| **Tag** | tag | 2 px | 100% | jump | Workspace |
| **Flash** | frame | 5 px | 100% | flash | accent |

Every preset has 16 px corners, sits outside the window and has no blend. Choosing a preset keeps whether the highlight is on, **Signals**, **Hide in full screen** and **Skip these apps**.

**Customise** splits the look into **Shape** (style, width, roundness and placement), **Colour** (colour, opacity and blend) and **Effects** (dimming and motion). One part is open at a time; the others show a line saying what they hold. Controls that would change nothing stay hidden: the colour picker shows once the colour is **Custom**, **Blend** only for Frame and Tag, which fade their edge, and the dimming slider once **Dim others** is on. With the style set to **None**, nothing is drawn around the window, so only dimming is left to tune.

Once you change a control, your look shows as **Custom**. It stays there while you try other presets, so choosing **Custom** again brings your changes back. To keep it for good, choose **Save as preset** under the preview and give it a name. Your presets sit beside the built-in ones; saving under the name of one of your presets replaces it, and the bin on its card deletes it.

## Signals

With **Signals** on, the mark turns amber while a leader menu is open and dashed while window management is paused.

The mark moves to a newly focused window at once; choose **Glide** under **Motion** to have it slide there instead. It stays on a window while you drag or resize it, as if part of it; turn on **Hide while moving** to have it hide instead and come back once the window is still. It hides over full-screen windows (unless **Hide in full screen** is off), for apps in **Skip these apps**, while Mission Control, App Exposé or Show Desktop is open on macOS, and when no window has focus. Dialogs, alerts and system prompts are never marked: on macOS only standard windows are, on Windows dialog boxes are skipped, and on X11 windows of the dialog type are. Nimble's own window is marked too, so you can watch the mark change as you tune it; its leader menu never is.

On macOS the mark briefly hides when Nimble rearranges the layout, switches Workspaces, or changes focus inside an Accordion with a shortcut. It reappears around the focused window once the move finishes, including when retile animation is on.

## Workspace colours

With the colour set to **Workspace**, the mark takes the colour of the Workspace the window is on. A Workspace in `tiling.toml` can name its own:

```toml
[[workspaces.named]]
name = "Code"
color = "#2c7a68"
```

A Workspace without a colour uses the plate colours in turn, by its position. A window with no Workspace uses the accent.

## settings.toml

The same settings live under `[highlight]` in `settings.toml`:

```toml
[highlight]
enabled = true
mark = "frame"          # frame, aura, corners, tag or none
color = "accent"        # accent, system, desk (Workspace) or "#rrggbb"
blend = 0               # 0 to 100
width = 2               # 1 to 12 pixels
opacity = 100           # 10 to 100
roundness = 16          # "auto" or 0 to 24 pixels
placement = "outside"   # outside, center or inside
dimOthers = 0           # 0 to 60
motion = "jump"         # jump, glide or flash
signals = true
hideInFullScreen = true
hideWhileMoving = false
ignore = []             # bundle IDs, program names or window classes

# Your own presets, each a name and any of the look's keys above.
[[highlight.presets]]
name = "Bold corners"
mark = "corners"
width = 6
color = "desk"
```

Focus also keeps your last hand-tuned look under `custom`, a table with the same keys, while you try presets. A preset with no name, the name of a built-in preset, or the name of an earlier one is skipped.

Under the system's reduced-motion setting the mark always jumps.

## Platforms

- **macOS:** the mark has a see-through window of its own, just around the focused window, which macOS moves as it moves the window. The window server tells Nimble each time the focused window moves or resizes, whether by the mouse, the keyboard, a tiling tool or the app itself, and gives its new frame, so the mark keeps up. Nimble uses the same private window-server calls as JankyBorders for this; where a macOS lacks them, it follows Accessibility's notifications, which can come late during a drag. A see-through window on each display only dims the other windows.
- **Windows and Linux on X11:** Nimble draws the mark in a see-through window on each display that ignores the pointer.
- **Windows 11:** a Frame 1 px wide, at 100% opacity, with no blend, no dimming and a custom `#rrggbb` colour uses the system's own window border instead, restored when focus moves and when Nimble quits. Accent, system and desk colours use the overlay. The native border is skipped for ignored apps, full-screen windows and Nimble's leader menu, and while a signal shows.
- **X11 without a compositor:** the mark is drawn solid, without glow or fading.
- **Wayland:** apps can't draw over other windows, so **Focus** shows a snippet for Hyprland, sway or niri to copy into the compositor's config. Other compositors get a note, and nothing is drawn.

The highlight makes no network requests.
