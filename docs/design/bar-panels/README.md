# Bar panel design · #182

Open `index.html` in a browser. It works offline and never reads the Mac: every value, app, device and date is sample data, and **Open Activity Monitor**, mute and output switching only change the page.

- **In the bar** shows a whole display at its real size in points, with the panels behind their readings. Click a reading to open its panel and press `Esc` or click outside to close it.
  - **Layout:** **Three wings**, **Centre wing**, **Full bar** and **Right rail**. Centre wing is its own layout (#161), not the middle wing of Three wings.
  - **AI usage display:** **Lowest balance** (default) keeps the single ring. **By provider** shows each provider's local icon and its remaining percentage, side by side on top bars and stacked down a rail. Try **Edge cases** for a stale value and an unknown provider without a reading.
  - **Display:** **MacBook Pro 14″** (1512 × 982 points) or **MacBook Air 13″** (1470 × 956), which is under 1,500 points and so narrow.
  - **Fit** scales the whole display down uniformly to the page, never above 100%; **Actual size** shows it 1:1 and scrolls. The caption gives the display and scale. **Camera outline** draws the camera housing's edge, to check that nothing sits under it.
  - **Replay grow-out** (Centre wing only) folds the wing into the camera and grows it out again, as when the bar hides and appears.
- **All five** shows every panel at its real width, with the question each one answers.
- **Edge cases** swaps in short history, high load, a pressure warning, low battery with an unknown estimate, worn battery health, a fixed-level output, a failed output switch, ISO week 53 and AI usage below 10%.

## Bar

The bar follows #153's three-wings image (`docs/design/workspace-bar/images/three-wings.png` at `17a16ad`) and the shipped `bar.css` and `CentreWing`. It shows #153's daily-driver setup: seven Workspaces, 6 current on this display, 2 showing on HISENSE and 4 empty.

- **Groups:** the left group shows the focused app (tile and name) and the selected AI usage display, separated by a divider. There is no Apple menu. Keep the existing focused-app indicator passive: no chevron, menu or extra tab stop. The Workspaces split at the camera with the extra one on the left: 1–4, the camera, then 5–7. The right group is CPU and Memory, a divider, the display-awake cup, Battery and Volume, a divider, then the date and time.
- **Three wings:** three black wings hang from the top edge, each as wide as its contents, 32 points tall, with the desktop showing through the gaps. The left wing starts at the display's left edge and the right wing ends at its right edge. Where a wing meets the top edge beside a gap it flares out with an 11-point inward curve, and its bottom corner beside the gap is rounded at 11 points. The centre wing stays centred on the camera: its two Workspace rows are equally wide, with `minmax(0, 1fr)` on either side of a camera column as wide as the housing plus 16 points, so 4 and 5 sit just clear of it. The left wing is intentionally shorter than in #153’s image.
- **Centre wing:** one black wing holds the whole bar. Anchor the camera column, not the midpoint of the silhouette. Pack the focused app and AI next to slots 1–4, and slots 5–7 next to the readings, with a 2-point gap between neighbouring groups. Each half takes only the width of its own contents. The shorter half ends early rather than adding a blank spacer to match the other side. Only its outer ends flare and round. It is never wider than the display less 12 points a side; past that, either half scrolls sideways. When the bar appears (choosing the layout, switching display, returning to **In the bar**) the halves slide out from behind the camera and fade in over `--wing-motion` (`--d3`, 260 ms) with `--ease`, then stay out. Opening a panel or switching a Workspace never replays it. A panel left open across the switch waits for the wing, then drops from its reading. Under reduced motion the wing appears at once.
- **Full bar:** the same contents and positions as Three wings on one black band.
- **Right rail:** 48 points wide and full height. From the top: the focused app's tile and the AI ring, a divider, then the Workspaces; the readings sit at the bottom. The camera row stays clear of windows.
- **Camera:** the housing is drawn over everything, as the hardware is. In every layout no control sits under it.
- **Current Workspace:** a white pill with a bold black number and no occupied dot. Keep the name in the tooltip and accessible label, not in the bar. The Workspace showing on the other display keeps its ring. Occupied slots are bright with a dot; empty ones are dimmed.
- **AI usage display:** the Bar page offers **Lowest balance** or **By provider**. In the second mode show providers in id order. For each one, take the lowest remaining percentage across its quota windows, not an average or the percentage used. Give each a bundled mark (the prototype shows Claude, Codex and Gemini), with a monogram for unknown providers. Tooltip and accessible text name the provider, limiting window, balance and stale age. Keep stale values visibly distinct; a provider with no reading shows its mark and a dash. This changes only the presentation of the existing local usage data, not how it is collected.
- **CPU icon:** a 16 px chip with a solid die and three pins a side, tinted with the CPU plot colour. It replaces the trace glyph. Memory keeps a separate RAM-module icon with three chips and a notched edge connector, so the two still read apart when Memory is icon-only.
- **Narrow displays:** below about 1,500 points the front app folds to its tile, Memory drops its value, and the date goes. Every Workspace and reading stays reachable.

## Shared frame

- **Surface:** the bar's black (`--bar-bg`) with `--on-float` text, `--bar-radius` (11 px) on all four corners and `--lift` once. Add a 1 px inner hairline at `--on-float` 10% so a black panel stays visible on a dark wallpaper. It is an edge, not a second border.
- **Position:** 6 px clear of the wing, band or rail that owns the reading: the right wing in Three wings, the whole wing in Centre wing. Centre on the reading, then shift just enough to keep 6 px from the display edge. On a rail, open beside it with the same gap and align with the reading's top, kept 6 px inside the display.
- **Widths:** CPU and Memory 360 px; Battery, Volume and Clock 320 px. Clamp to the display. On a short display, scroll the panel body rather than shrinking charts: a panel is never taller than the display below its 6 px gap.
- **Header:** the title in Geist at 650, 15 px, with a muted note on the right, such as the sample rate, power source, output type or time zone. The title takes focus on open, except in Volume, where the slider does (or the selected output when the level is fixed).
- **Composition:** lead with the reading (34 px at 600, with the unit at 16 px and muted). Separate groups with a 1 px `--on-float` 10% rule and a Geist Mono eyebrow (10 px, uppercase, 0.06em). There are no nested cards: on black, rules read better and keep inner radii out of the panel's 11 px corners.
- **Colour:** CPU uses the existing System plot colour (`--t2-fg` mixed 78% with `--on-float`); Memory and the volume level use `--accent`. Status colours always come with words. Signal amber is used only for display awake.

## Charts

- Charts are drawn at their real pixel width and redrawn on resize, so lines, dots and labels never stretch. The current System chart scales a 120 × 100 viewBox to fit, which distorts them.
- Each chart has a 46 px right gutter for scale labels, a solid baseline, a dashed midline and a top line. Labels sit on a black halo so lines never run through them.
- Fill under the line fades from 30% to 2%. The latest sample has a dot and a soft halo. The time axis reads **60 s ago** to **now**.
- **Inspect:** move the pointer, or focus the chart and use `←` `→` `Home` `End`. The cursor snaps to a real sample. A tooltip and a polite live region give its age and value, such as `−4 s · 22%`.
- **Missing history:** plot only the samples received, with the newest at the right edge. Leave the rest blank and mark it **No samples yet**. Never backfill with zeroes.

## What each panel answers

- **CPU: Is this a spike or sustained load?**
  - The 0–100% scale stays fixed. Today's chart rescales to the peak in steps of 25, which makes 20% look busy.
  - The chart shows the dashed average with its value in the gutter, and marks and labels the peak.
  - Each core gets one meter in the system's order, and an unavailable core is hatched. Show the performance and efficiency counts as a caption, without guessing which meter belongs to which type.
  - Top apps: five rows of app tiles (`initials` and `tileTone`), percentages of one core (which can pass 100%), bars scaled to the busiest app, and **Open Activity Monitor**.
- **Memory: Is memory tight, and where did it go?**
  - Used and installed memory come first, with pressure as a separate pill (**Normal pressure**, **Pressure warning**, **Critical pressure** or **Pressure unavailable**).
  - The history plots used GB on a fixed scale from 0 to installed memory, so the trace never jumps when the bounds change. Keep it beside `cpuHistory` from the bar's existing 2 s reading, so it is full as soon as the panel opens.
  - The strip uses installed memory as its denominator. Apps, Wired and Compressed make up used memory; Cached files is separate, and the rest is shown as free.
  - Compressed moves from `--warn` to `--t5-fg`, so a normal reading never looks like a warning.
  - Swap has its own row, below a dashed rule, as used of total from `vm.swapusage`, and is never part of the strip. Rank apps by `phys_footprint`.
- **Battery: How long, and in what condition?**
  - A large gauge pairs the charge with a direction: green with a bolt while charging, red with the words **Low battery** at 20% or less on battery, otherwise ink.
  - Write *until full* or *left*. If the estimate is unknown, show **Estimating time**; when fully charged, show **Fully charged** and no time.
  - Health has its own group: maximum capacity with a small meter, cycle count (a dash if unknown) and condition in words.
  - `Alt+C` (`⌥ C` on macOS) toggles display awake. While on, show the amber cup in the bar and its note in Battery; click the cup or press the shortcut again to stop. Neither appears while off. The prototype simulates this without changing the Mac’s sleep settings.
- **Volume: What am I adjusting, and through what?**
  - Put the active output's name and icon above the level.
  - The slider, mute button and level sit on one row. Mute keeps the level, greys the fill and strikes through the value; moving the slider unmutes.
  - A fixed-level output disables only the slider and mute, hides the slider thumb, explains why and keeps the picker usable.
  - The selected output gets a tint and a check mark. Commit a switch only on success. If it fails, keep the last confirmed output and say so inline.
- **Clock: Where does today fall?**
  - Show the time to the minute, the weekday, the full date, and the ISO week and day of the year.
  - The month always has six rows with a labelled ISO week gutter, so the panel never jumps. The current week number is in accent, today is a filled accent tile, and weekends and days from other months are dimmer.
  - Paging months leaves the time and date alone. **Today** is disabled on the current month. There are no events.

## Motion

- On open, fade in and move 4 px away from the anchor over `--d3` (260 ms) with `--ease`: down from a bar, sideways from a rail. Don't scale the panel or its type. This replaces today's grow from a squashed scale.
- Crossfade a changed month over `--d2` (180 ms). Tint a newly selected output over `--d1` (120 ms). The Workspace pill changes colour over `--d2`.
- Nothing moves at rest. Reduced motion turns all of it off.

## Sampling

The bar's 2 s reading already carries CPU percent and history; add used memory history alongside it. Per-core load, the memory breakdown, swap, top apps, battery health and output devices are read only while their panel is open.

## Changes in this revision

The earlier study squeezed a short bar into the page: the Workspaces 1–5 sat on the left, the readings on the right, a dashed box stood in for the camera, and **Wings** only rounded two inner corners. It had no left group, no centre wing on the camera, no desktop gaps and no Centre wing layout.

- The stage is now a whole MacBook Pro 14″ or MacBook Air 13″ in points, with wallpaper, tiled windows and the camera housing, scaled uniformly rather than reflowed.
- Three wings, Full bar and Right rail keep #153's group positions: the left group, Workspaces 1–7 split 1–4 and 5–7 around the camera, and the right group.
- Three wings has three content-fitting wings with inward curves and visible gaps. Centre wing keeps the shipped grow-out but fits each side independently.
- Panels are placed in display points, so they stay 6 px under their owner at any preview scale, and chart inspection maps the pointer through the scale.
- The five panels, their widths, focus, motion, the white Workspace pill and display awake (`⌥ C` and the cup) are unchanged.

## Verified

Checked in Chrome through Playwright, offline, at 2× and 1:1, on both displays, with every layout and every panel:

- **Wings against #153:** the top 55 points of Three wings on the MacBook Pro were compared side by side with `three-wings.png`. The curved joins, separate surfaces and camera split follow that reference; the menu-free left group is intentionally shorter.
- **Camera clearance:** no slot, reading or left-group control overlaps the camera housing in any layout on either display. 4 ends 8 points before the housing and 5 starts 8 points after it (11 in Centre wing). The hairline seam where Centre wing's halves meet its camera column is closed. The camera column stays centred on each display even when the two halves differ in width.
- **Narrow:** on the MacBook Air the front app shows only its tile, Memory only its icon and the date is gone. The packed Centre wing measures about 955 points on the Air and 1,114 on the Pro. The group gaps measure 2 points on each side, with neither side covering the camera.
- **Panels:** all five open from both wings layouts, Full bar and Right rail on both displays, 6 points under the owning wing or band (38 points from the top) and centred on their reading unless held 6 points from the display edge. On a rail they open 6 points from it, level with the reading or held inside the display. `Enter` opens a panel and focuses its title (the slider in Volume); `Esc` closes it and returns focus to the reading.
- **Centre wing motion:** midway through the grow-out the halves are partly translated and partly faded. Once finished, opening a panel or switching a Workspace starts no animation. **Replay grow-out** folds the wing and then grows it again. With reduced motion, neither the wing nor a panel animates.
- **Keyboard:** in Centre wing, `Tab` reaches 1–7 and then every reading in order. `⌥ C` still turns display awake off and on.
- **Offline:** no network requests and no console errors. Light and dark hosts, **Fit** at 1,000 px wide (64%) and **All five** still render.
