# Split wings for the Workspace bar

Two proposed appearances share the same controls. Choose one per display. The images use sample readings and seven Workspaces from the daily-driver setup. [Try both layouts and all three detail panels](split-wings-status.html).

## Continuous

One black band joins the camera housing, Workspace buttons and status widgets. Give the left edge to AI usage, CPU and memory. Give the right edge to battery, volume and local date and time. A click on the quota opens the AI panel beneath the notch.

![Continuous black band with Workspace 4 selected and four provider balances in the AI panel](continuous.svg)

## Three wings

Keep the same positions and show the desktop through two gaps. The left and right wings fit their contents. The centre wing remains centred on the physical camera as readings change. With seven Workspaces it shows 1–4 on the left of the camera and 5–7 on the right. Clicking the CPU reading unfolds the shared panel beneath the centre wing.

![Three separate black wings with open desktop between them and CPU history and memory in the centre detail panel](three-wings.svg)

## Behaviour to ship

- Read the configured Workspace order and names. Seven is an example. Split the list around the camera, with the extra item on the left for odd counts. Use a bright label and underline for the selected Workspace. Click or keyboard activation uses Nimble’s existing switch action. Update selection from the manager, including switches made elsewhere. Each display retains its own selection.
- Use the actual camera exclusion area on a MacBook. On an external monitor retain the same groups and reclaim the camera gap. Support top, bottom and either side per display. Stack the groups along a side rail with upright labels and open details towards the desktop. The illustrations show the top-edge treatment.
- Show the lowest available AI quota on the left. **AI usage** lists Codex, Claude, Pi and Antigravity with remaining percentages, limit windows and reset times when supplied. Distinguish missing and stale readings. Accept local plugin data and explicit refresh actions under Nimble’s existing network policy.
- **System** shows CPU percentage and recent history plus memory used, total and percentage. **Device** shows charge and power source, volume and mute, local date and time. Keep the existing display-awake indicator and toggle available in the daily-driver preset.
- Open the relevant tab from either wing. Keep one panel per display, attached to the centre. Switching tabs preserves the Workspace selection. Escape, the close control or a second activation dismisses it. Respect reduced motion and preserve the focused app during passive updates.
- On narrow displays shorten the date and move secondary readings into the shared panel first. Keep the current Workspace, a way to reach every Workspace and every details tab available by keyboard. Avoid overlap with the physical notch, system menu bar and Dock.
- Let users enable, reorder or hide widgets and choose placement per display. Start extensions with versioned local widget data. Preserve the existing recovery command and isolation journal. Covering a parked-window sliver remains a separate experiment.

## Acceptance

1. Toggle both appearances on a notched MacBook and an external monitor. Compare the closed bar, current Workspace and each open panel. Change the external monitor’s selection and reconnect it.
2. Verify all seven destinations and every widget remain reachable at narrow widths. Repeat with an even Workspace count, long names and empty Workspaces. Keyboard focus, selection and stale state must be distinguishable.
3. Change mute, volume, power source and quota freshness. Verify each summary agrees with its detail panel. Opening a panel must use available local data without initiating an account lookup.
4. Verify the four edge placements, native menu reveal, full-screen behaviour and panel dismissal. Closing or disabling the bar must release reserved space and leave windows recoverable.
