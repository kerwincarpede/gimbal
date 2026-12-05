# Design language

How Nimble looks and moves: the mark, colour, type, shape and motion. The tokens live in `src/nimble/src/App.css`; this page says what they are for. For UI text, see [writing.md](writing.md).

## The idea

Nimble puts things where they belong, quickly. The interface is calm and neutral so your apps and keys stand out, and it moves only to answer something you did. The cheek lives in the mark, not in the copy: UI text stays plain.

## The mark

Three windows of a layout. Two have landed; the third, the **stray tile**, hangs tilted just above its dashed slot, almost in place. It says workspaces at a glance, and the tilt gives it attitude.

It is drawn on a 120 grid in `src/app/NimbleMark.tsx`:

| Part | Geometry | Colour in the app | Colour on the app icon |
| --- | --- | --- | --- |
| Main window | `x 14, y 16, 42 × 88`, radius 11 | `--ink` | white |
| Window buttons | two dots at `(24, 26)` and `(32, 26)`, r 2.6 | `--bg` at 50% | accent at 55% |
| Second window | `x 64, y 64, 42 × 40`, radius 11 | `--ink` at 34% | white at 50% |
| Slot | `x 65.5, y 17.5, 39 × 37`, radius 10, dashed `5.5 4.5` | `--ink` at 35% | white at 45% |
| Stray tile | `x 64, y 16, 42 × 40`, radius 11, moved `6, -7` and turned `-13°` about its centre | `--accent` | amber `#f6b032` |

- **Sizes.** At 40 px and above the mark shows the slot and window buttons. Below that it drops them and keeps the three shapes; it reads down to 12 px.
- **Theme.** In the app the mark takes the theme's tokens, so it follows light and dark on its own. Never give it fixed colours.
- **Keep the tilt.** The stray tile is always tilted at rest. Don't straighten it, recolour one window, add a fourth, or put the mark in a box of its own.

### The logo

The logo is the mark beside the wordmark **nimble**: lowercase Instrument Sans at weight 650, tracked in to `-0.035em`, set at 0.92 of the mark's height with a gap of 0.3 of it. The i is dotless (`ı`) and dotted with its own stray tile: a small accent square, tilted like the one in the mark. `src/app/NimbleLogo.tsx` draws it as one image named "Nimble", so screen readers never spell out the wordmark.

- The toolbar shows the logo with an 18 px mark; the first-run welcome shows it with a 64 px mark.
- Where the name is part of a sentence, write "Nimble" in plain text. The lowercase wordmark is only ever the logo.

### App icon

The app icon is the mark on a rounded accent tile, white windows and an amber stray tile: `src-tauri/icons/source/app-icon.svg`. Sizes of 44 px and under come from `app-icon-small.svg`, which leaves out the slot and window buttons. The docs site uses the same tile for its logo and favicon. On macOS the menu bar shows the small mark alone, without the tile, in outline to match the system's menu bar icons (the stray tile stays filled), as a black template image that the menu bar tints to match its other icons: `tray-icon.svg`. Windows and Linux show the app icon in the tray. See the [icon README](../../src/nimble/src-tauri/icons/source/README.md) to regenerate.

## Colour

Colour is a role, not decoration. Each role has a token, redefined for dark mode; the dark theme is designed on its own, not inverted.

| Role | Tokens | Used for |
| --- | --- | --- |
| Neutrals (graphite) | `--bg`, `--chrome`, `--surface`, `--surface-2`, `--sunk`, `--line`, `--line-2`, `--ink`, `--ink-2`, `--ink-3` | Almost everything. Ink steps from primary text to hints. |
| Accent (periwinkle) | `--accent`, `--accent-hover`, `--accent-soft`, `--accent-edge`, `--focus` | The main action, selection, focus rings, and the mark's stray tile. |
| Signal (amber) | `--signal`, `--signal-2`, `--signal-ink`, `--signal-soft` | Leader keys and what belongs to them, and active states toggled by a key, such as keeping the display awake. Not a warning colour. |
| States | `--ok`, `--warn`, `--bad`, `--info`, each with `-soft` | Readiness and results. |
| Action kinds | `--ty-app`, `--ty-folder`, `--ty-url`, `--ty-cmd`, `--ty-launch`, `--ty-rearrange`, `--ty-menu` | What a leader key does, on the keyboard map and in the overlay. |
| Tints | `--t1`…`--t6` (`-bg`, `-fg`), `--c1`…`--c6` | `--t*`: an app's initials on a coloured tile. `--c*`: a workspace's colour plate. |

The Hyper mark blends accent into signal through OKLCH, the one place the two meet.

## Type

- **Instrument Sans** (`--ui`) for the interface, at 13.5 px with tabular figures.
- **IBM Plex Mono** (`--mono`) for anything you could type: keys, commands, paths, URLs, and small uppercase eyebrows.
- The Workspace bar uses **Geist** at 13 points with tabular figures and **Geist Mono** for keys, paths and section labels.
- Headings are short, semi-bold and slightly tight (`letter-spacing` around `-0.03em`).

## Shape

- Small radii that grow with the object: 5 px for tags and tiles, 6–7 px for keycaps, buttons and inputs, 8–11 px for plates, cards and floating bars, about 22% of the side for the app icon.
- **Keycaps are the recurring object** (`.kc`): a raised top with a hard bottom edge (`--key-edge`) that sinks when pressed. Anything you press to trigger something can borrow that feel.
- Depth comes from one soft shadow (`--lift`) or a floating one (`--pop`), never stacked borders.

## Motion

Motion answers something you did, then stops. At rest, nothing moves.

- **Tokens.** `--ease` for most moves; `--snap`, which overshoots, for things settling into place; durations `--d1` (120 ms) for presses and hovers, `--d2` (180 ms) for colour, `--d3` (260 ms) for views and panels arriving.
- **Small and quick.** Prefer transform and opacity. Keep a move under 300 ms unless it is a deliberate moment, such as the mark landing.
- **Reduced motion.** Under `prefers-reduced-motion`, `App.css` turns animations and transitions off everywhere; feature stylesheets set `transition: none` on what they animate.

### How the Workspace bar moves

The bar's motion comes from the active bar preset, not the app tokens, so users can tune it on the **Bar** page. `src/nimble/src/bar/motion.css` defines `--motion-fast`, `--motion-base` and `--motion-slow` as the studio's base durations times the preset's **Speed** (Default 1.5, so 1.5 times slower). **Bounce** sets the overshoot of `--motion-spring`, and **Stagger** the delay between capsules.

- **Opening.** When the bar appears, capsules drop in one after another and the notch extension unrolls from the top edge. The preset's **Opening** switch turns this off.
- **Hover and press.** A capsule settles half a point under the pointer; a pressed reading or Workspace shrinks slightly and springs back.
- **Switching.** The current Workspace's marker glides to its new slot, through the notch when it crosses it, and settles with the spring. With **Notch sweep** on, a light runs along the notch the way the marker went.
- **Panels.** With **Panels open** set to **From capsule**, a panel grows from the capsule that holds its reading; **Drop** keeps the plain drop. A panel that replaces another moves across from it, and a closing panel shrinks back into its capsule before the window lets it go.
- Only transform, opacity and clip-path animate. Under Reduce motion every bar animation and transition is instant.

### How the mark moves

| When | What it does |
| --- | --- |
| Nimble's window first opens, and on the first-run welcome | **Lands**: the windows appear, the stray tile flies into its slot, holds a beat, then pops back to its tilt (1.25 s). |
| A workspace launch or rearrange finishes, wherever it started | The toolbar mark lands again: the windows are where they belong. |
| You hover it | The stray tile leans toward its slot and thinks better of it. The wordmark's tittle leans with it. |

The logo's tittle lands with the mark. Landing is passed in as a prop (`enter`, `cue`); the mark never animates on a timer.

### Poses, while Nimble waits

The update dialog is the one place the mark loops, and only while Nimble is waiting on something. Each state has a pose (`pose` on `NimbleMark`), drawn at 44 px so the slot shows:

| State | Pose | What it does |
| --- | --- | --- |
| Checking for updates | `peek` | The stray tile rocks on its corner, looking around. |
| An update is available | `float` | The tile hovers above its slot, about to drop in. |
| Installing | `swap` | The old tile is flicked away and a fresh one drops into place, over and over. The slot fills from the bottom with the download's progress (`fill`), or stays empty when the size is unknown. |
| Up to date | `home` | The tile settles into its slot and stays: the only time it sits straight. |
| Something went wrong | none | A warning icon instead; the mark doesn't joke about failures. |

