# Workspace bar studio · #189

The design reference for [#189](https://github.com/kerwincarpede/nimble/issues/189). Rebuild the bar to match this page and these values.

- `index.html` is the interactive studio. Open it in a browser. Every control on the right changes the bar live, and **Copy settings** prints the values as JSON. Its `DEF` object is the Default preset.
- `settings.json` holds the Default preset under `default`. Keys under `studioOnly` drive the studio itself (wallpaper, zoom, example states) or map to existing settings. They are not preset values:
  - `position` maps to each display's layout.
  - `aiMode: "each"` maps to `aiUsage.display = "byProvider"`.
  - `reduce` follows the macOS **Reduce motion** setting.
- `screenshots/` shows the Default preset at actual size, with sample readings.

| Screenshot | Shows |
| --- | --- |
| `01-default-glass-both-displays.png` | Glass, grouped capsules. Workspaces 1–4 around the notch on the built-in display, 5–8 in the notch tab on HISENSE. |
| `02-black.png` | The Black theme. |
| `03-workspaces-left.png` | `wsPlace: "left"`: the Workspaces as the first capsule on the left. |
| `04-rail-left.png` | A left rail as a column of capsules; the Workspaces stay at the notch. |
| `05-glass-light-wallpaper-cpu.png` | Glass with Auto text over a light wallpaper, with the CPU panel open. |
| `06`–`12` | Each panel in Glass (AI usage, CPU, Memory, Battery, Sound, Clock), and AI usage in Black. |

The studio draws the blur with CSS over a fake wallpaper. In Nimble, glass needs native macOS views behind each capsule, the notch extension and the panel. The resets chip appears only when a provider reports resets, which none do today.

## Units and meanings

- Sizes are points. `tint`, `ptint`, `rim`, `spec`, `edgeA` and `shadow` run from 0 to 1. `sat` is a saturation multiplier.
- `speed` multiplies every duration, so 1.5 is 1.5 times slower than the studio's base timing. `bounce` sets the spring overshoot from 0 to 1, and `stagger` is the delay between capsules in milliseconds.
- `sleeve` is the notch extension: `black`, `glass`, or `split` for two glass capsules beside the camera.
- `cur` is the current Workspace marker: `pill`, `ring`, `bar` or `dot`.
- `wsPlace` is where the Workspaces go: `notch` (a notch tab on displays without one), `auto` (the left capsule on displays without a notch), or `left`.
