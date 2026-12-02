# Focus highlight

Nimble can mark the window you're typing into, so you can see where your keys go without a separate border tool. It is off until you turn it on in **Focus**, in the toolbar.

## Designs

**Focus** offers six designs. Each one is a starting point: change any control and the preview shows the result at once.

| Design | Mark | Width | Opacity | Motion | Colour |
| --- | --- | --- | --- | --- | --- |
| **Frame** | frame | 4 px | 100% | glide | accent |
| **Aura** | aura | 4 px | 65% | glide | accent |
| **Spotlight** | frame, other windows dimmed 45% | 1 px | 60% | glide | accent |
| **Corners** | corners | 3 px | 100% | glide | desk |
| **Tag** | tag | 2 px | 100% | glide | desk |
| **Flash** | frame | 5 px | 100% | flash | accent |

**Reset** goes back to Frame and keeps the highlight on or off as it was.

## Signals

With **Signals** on, the mark turns amber while a leader menu is open and dashed while window management is paused. The mark hides while you drag a window, over full-screen windows (unless **Hide in full screen** is off), for apps in **Skip these apps**, and when no window has focus. Nimble's own windows are never marked.

## Desk colours

With the colour set to **Desk**, the mark takes the colour of the desk the window is on. A desk in `tiling.toml` can name its own:

```toml
[[desks.named]]
name = "Code"
color = "#2c7a68"
```

A desk without a colour uses the plate colours in turn, by its position. A window on no desk uses the accent.

## settings.toml

The same settings live under `[highlight]` in `settings.toml`, and a computer can override them in `computers.toml`:

```toml
[highlight]
enabled = true
mark = "frame"          # frame, aura, corners, tag or none
color = "accent"        # accent, system, desk or "#rrggbb"
blend = 0               # 0 to 100
width = 4               # 1 to 12 pixels
opacity = 100           # 10 to 100
roundness = "auto"      # "auto" or 0 to 24 pixels
placement = "outside"   # outside, center or inside
dimOthers = 0           # 0 to 60
motion = "glide"        # jump, glide or flash
signals = true
hideInFullScreen = true
ignore = []             # bundle IDs, program names or window classes
```

Under the system's reduced-motion setting the mark always jumps.

## Platforms

- **macOS, Windows and Linux on X11:** Nimble draws the mark in a see-through window on each display that ignores the pointer.
- **Windows 11:** a Frame 1 px wide, at 100% opacity, with no blend, no dimming and a custom `#rrggbb` colour uses the system's own window border instead, restored when focus moves and when Nimble quits. Accent, system and desk colours use the overlay. The native border is skipped for ignored apps, full-screen windows and Nimble's own windows, and while a signal shows.
- **X11 without a compositor:** the mark is drawn solid, without glow or fading.
- **Wayland:** apps can't draw over other windows, so **Focus** shows a snippet for Hyprland, sway or niri to copy into the compositor's config. Other compositors get a note, and nothing is drawn.

The highlight makes no network requests.
