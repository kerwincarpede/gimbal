# Verify Nimble on your Mac before switching at login

Use this sheet for the installed-release trial in [#110](https://github.com/kerwincarpede/nimble/issues/110). Set up with the owner, then run the checks in order with their consent. Run each applicable check with fixtures on the laptop, HISENSE and SAMSUNG. For a transfer or display change, record what happened on both the source and destination. Repeat with the laptop alone and with each display arrangement you intend to use daily. Keep a separate result table for each arrangement.

## Trial details

- Date, operator and consent for the trial, including any unplug, sleep, force quit, Accessibility change or login cycle: ___
- Installed Nimble version, channel, release tag and source commit SHA: ___
- macOS version and build, Mac model, SketchyBar config revision and AeroSpace version: ___
- Prerequisite sign-offs for [#107](https://github.com/kerwincarpede/nimble/issues/107), [#108](https://github.com/kerwincarpede/nimble/issues/108) and [dotfiles #3](https://github.com/kerwincarpede/dotfiles/issues/3): ___
- Configuration folder or export, original login preferences and rollback setup: ___

Start the hands-on trial once the prerequisites above are signed off. A step marked **needs #NNN** depends on that issue's behaviour reaching the installed build. For a missing dependency, record **Untested**, the issue and the build. A CLI check can provide evidence for the underlying operation. The corresponding UI check still needs its own evidence. Use the [design walkthroughs](design/workspaces/walkthroughs.html) for the proposed screen flow.

## Prepare a reversible session

- [ ] Use a clean test configuration and disposable windows only. Save work and close everyday windows before enabling placement. Export or back up your Nimble configuration and record the SketchyBar configuration and login settings so you can put them back.
- [ ] Keep AeroSpace installed with its working configuration and rollback instructions. Record how it starts at login. Quit AeroSpace and yabai for the baseline and prevent their login launch for the unopposed login trial. Quit BentoBox for the baseline. Record any other placement tools and quit those that can move the test windows.
- [ ] In **System Settings → Privacy & Security → Accessibility**, verify access for the installed Nimble app. Confirm that `nimble status` comes from that copy and reports `permission: true`. Keep **Resume window management at login** off until task 6.
- [ ] Record your native Space on each display, **Displays have separate Spaces**, Stage Manager, fullscreen state, mirroring and the primary display. Record each display's name, UUID, current index, full bounds and usable work area in desktop points. Note where the displays meet, especially at the bottom corners. Start with normal windows in the intended Space and retain the original settings for rollback.

### Capture diagnostics at each checkpoint

Take `nimble status` before and after each action. Keep a timestamped `nimble subscribe` capture across the switches, bar restarts and disruptions. If the host stops, save the disconnect and the first full snapshot after reconnecting. Record commands and exit status, and save any relevant Nimble errors.

- Keep `enabled`, `ownership`, `paused`, `permission`, `conflict`, `workspaceRequestedMode`, `workspaceMode`, `workspaceFallbackReason`, `recoveryError`, `workspaceError`, `tilingError`, `shortcutError` and `loginManagementReason` when present.
- Keep the Workspace names, `displayId`, `appKitScreenIndex`, active and focused flags, `lastFocusedWindow`, `focusedWindowAppName` and `focusedWindowBundleId`. Match SketchyBar to the current display UUID and index. Save bar screenshots for the checkpoints.
- For each fixture, use a stable test label and record its app, title, display, Space, Workspace, visibility and observed `(x, y, width, height)` in desktop points. Give same-title windows distinct visible contents and track them separately. Use a read-only window inspector for actual frames and note its coordinate origin. Record the actual focused window as well as Nimble's focus indicators. Take readings before acting, after the action and after recovery or settling. If opening an inspector changes focus, capture focus first.
- Check `desk-recovery.json` in Nimble's local app data directory read-only. Record whether it is absent or the counts of `entries` and `pending` in its versioned record. A cleared journal can remain on disk with both arrays empty. Keep the journal intact during recovery. Redact private window titles, paths and other personal data before sharing evidence.

## Task 2. Check ordinary windows, floats, exclusion and the overlay

- [ ] Open two disposable Ghostty windows and two browser windows. Give each pair identical titles and distinct contents. Leave one other fixture minimised. In the default focus-only mode, select an occupied Workspace, switch away to an empty one, then return. Expect inactive windows to stay in place and the occupied Workspace to return focus to its last eligible window. Record any focus macOS retains on the empty Workspace and whether the bar label clears when that window belongs to the previous Workspace.
- [ ] Repeat with isolation requested. Select **Isolated** in **Workspaces → Setup → Layout and switching** (**needs #107**), or use the [current CLI configuration](window-manager-cli.md#workspace-mode-and-recovery) for a separate backend check. On an admitted display arrangement, eligible windows park and return to the correct windows and frames on switching back. Observe the parked frame as well as the return and confirm the minimised fixture stays minimised. With Finder floats and same-title TextEdit documents on Workspace 6, run `nimble workspace-switch 7`. Record the exit code, selected Workspace, `nimble status`, each frame and the journal entries. Distinguish a skipped window (exit 0, Workspace 7 selected, named fallback reason, unchanged frame and no entry for that window) from a failed switch. Check that verified siblings still park and return to their own frames. Close siblings until one TextEdit document remains. Select 6, repeat `nimble workspace-switch 7`, switch back to 6 and repeat once more. Record status, frames and journal again: the remaining window should park and return without an old refusal or a management reset. Leave any case you did not run marked **Untested**.
- [ ] Float Finder and Rider, using **App rules → Float on its Workspace** (**needs #108**). Hand-place each float and record the frame. In focus-only mode it can remain visible when inactive. In isolation it parks with its Workspace and returns to its hand-placed frame. Repeat on a second window of one app to check that the frames stay distinct. Open the configured OpenWhispr overlay and switch within and across displays. Expect it to follow the focused Workspace without taking focus, joining the tile layout or entering the journal.
- [ ] **Needs #105, #108.** Give a disposable app such as Grab-it a saved frame and Workspace target in a test Bench. Park one of its windows, then choose **Exclude from management** in **App rules**. Expect a release in progress until it is reachable. Once excluded, check the frame before and after **Launch** and **Rearrange windows**. Expect the saved slot to remain and the run to report **Excluded · not positioned**. Check that **Capture** skips its frame and **Arrange** warns about it. Focus it and try a send on the same display. Expect its Workspace membership to change and its frame to stay put. Send it across displays, then try a bulk move with the excluded window focused. Expect it to move with eligible neighbours, stay floating, and keep its fitted frame on the next tick. Check that the bar reports the focused-window app. Run `nimble toggle-float` with that window focused. Expect exit 1 and the refusal on stderr. Trigger the same refusal with a key. Expect the reason in **Workspaces** and `keyActionError` until the next successful key action. Existing registration warnings in `shortcutError` should survive both refusals and successful commands. Remove the rule and reapply the Bench to confirm the saved placement works again.

## Task 3. Set up seven Workspaces and switch with SketchyBar running

- [ ] **Needs #106.** On a fresh test configuration, open **Workspaces** with management off. Expect an empty list. Add seven named Workspaces with colours and display assignments without opening or editing TOML. Start with five on HISENSE and two on the laptop as in the design. Verify preferred and actual displays, then use a per-Mac override to exercise SAMSUNG. Arrange at least two Workspaces on each display when testing per-display switching. Record the assignment used for each run.
- [ ] **Needs #107.** In **Keys**, set a switch and send-and-follow chord per Workspace and the previous, next and back chords. Try a duplicate and a reserved chord. Expect a visible error or an explicit conflict choice without stealing an unrelated shortcut. Save and reload, then check that the keys still select the intended names. Under **Layout**, exercise **Tiles** and **Accordion**, and record the requested and effective modes from the management strip after **Turn on**.
- [ ] Switch to the same target by keyboard and a SketchyBar click wired to `nimble workspace-switch NAME`. Start both runs from the same state. Expect the same focus and active Workspace, with the other displays keeping their selections. Compare Nimble with the bar's active and focused indicators and its app label. Test a tiled window, a float, an empty Workspace and an unmanaged window. Restart the bar and confirm it rebuilds from one complete snapshot, including `focusedWindowAppName` and `focusedWindowBundleId`.
- [ ] At the first and last entries in the configured order, use direct bindings for `workspace-previous --no-wrap` and `workspace-next --no-wrap`. Expect success with no change to frame, focus, display selection or the Workspace-change hook. Use `nimble workspace-back` to check that the no-op left back history intact. Run equivalent Leader Cuts commands without `--no-wrap` and verify both wrap across the ends and focus the destination.
- [ ] From a Workspace with tiled and floating fixtures, use `nimble workspace-send NAME`, then `nimble workspace-send-and-follow NAME` with another fixture. Verify selection and focus stay with the current Workspace for the first and follow the sent window for the second. Reset the fixtures, then run `nimble workspace-move-all-then-switch NAME` across displays. Expect eligible windows to arrive together and the destination to be selected. Tiles join its layout and floats fit in the destination work area. Verify the unrelated display and protected windows keep their frames, and compare the bar with the snapshot.
- [ ] **Needs #106.** While the bar runs, rename a Workspace with a Bench target and a direct key, reorder it, change its colour, then remove a test Workspace into an explicit destination. Check that managed references and membership follow the rename, order changes keep keys on the same names, and removal returns any parked windows before transferring members. The bar refreshes without stale names or display assignments. Check that unrelated configuration, comments and shell commands survive.
- [ ] **Needs #107.** In **Spacing**, set different side-by-side and stacked gaps, four outer gaps, an accordion offset and a HISENSE top override for the bar. Compare the preview and actual frames on all displays. Expect an omitted override to inherit the shared value and a disconnected display's override to persist. In **Events**, check `workspaceChanged` and `focusChanged` using local test commands. Check the variable chips, **Run now** and a visible failure result. Switch Workspaces and focus windows while comparing the recorded hook inputs with the bar.
- [ ] **Needs #112.** In the Workspace inspector, add disposable local commands under **When you switch to** and **When you leave**. Verify leave runs before enter after focus settles for 300 ms. Try rapid switches and verify only the settled destination's enter actions and the departed Workspace's leave actions run. Check the per-action result, including one failing command followed by a successful one. Repeat with management paused and off and verify no Workspace actions run. With a disposable Bench action, verify a switch caused by the Bench does not trigger another round of Workspace actions.

## Task 4. Interrupt management and verify recovery

Use a fresh set of known, journalled parked windows before each interruption. Record their frames before parking and confirm the journal contains them. Capture diagnostics just after the interruption and once the system settles. Compare every fixture with its own pre-park frame or the fitted frame on a connected display.

- [ ] **Hotplug.** With a Workspace focused on HISENSE and another active on the laptop, unplug HISENSE. Expect recovery to take precedence over new parking. Check the laptop's selected Workspace and existing windows, then select the missing display's Workspace and observe its fallback. Reconnect HISENSE and check that its Workspace and layout return, the laptop resumes its previous selection and SketchyBar rebuilds against the current UUIDs and indices. Repeat using SAMSUNG. For the preferred, actual and waiting indicators on the **Workspaces** page, **needs #106**.
- [ ] **Sleep and wake.** Put the Mac to system sleep and wake it with the displays still connected. Record the timestamps, topology and mode on either side. Expect the same set of reachable active windows and verified parked windows, or a safe fallback and recovery if topology changed. Bring the parked windows back and verify the journal clears.
- [ ] **Force quit.** Force quit only Nimble, leaving the fixtures alive, and record that the host disconnected. Launch the same installed app normally and capture the first status and frames. Expect recovery before any new placement, management off and no window left parked. Record any pending recovery before retrying.
- [ ] **Accessibility loss.** Revoke access for Nimble while fixtures are parked. Expect placement to stop and unresolved entries to remain available for recovery. Record `permission`, effective mode, ownership and the recovery error. Restore access to the same app, allow its recovery retry and verify all affected windows are reachable. Check for a cleared journal before running another trial.

After each case, use the [rollback steps](#roll-back) through the recovery and verification checks before creating the next parked set. On separate parked sets, exercise both **Bring all windows back** (`nimble bring-all-back`) and `nimble restore` so each has live windows to recover. Record which frames came from journal recovery and which returned to their pre-tiling session positions. A safe fallback must explain its reason. A run that only exercises fallback leaves successful isolation **Untested**.

## Task 5. Check native behaviour and BentoBox separately

- [ ] With BentoBox still quit, use a disposable float to try native macOS edge tiling, where available, and record the observed frame and focus. Return it to its original frame. Switch Nimble Workspaces and verify the native Space stays put. Use Mission Control to visit another Space and come back. Record the Space and focus on each display and confirm that a native-fullscreen or minimised fixture stays protected.
- [ ] Measure the actual corner frame during an isolated switch. Expect parking at the bottom right if clear, or the bottom left when the right is blocked. Record the on-screen sliver, display intersections and return frame. On an arrangement that touches both bottom corners of a display, or with mirroring already active, expect focus-only fallback with a reason and no new parked entries. Record which arrangements you exercised.
- [ ] In a separate consented trial, start BentoBox and use it on one disposable floating window. Record its frame and focus before and after the BentoBox action, then switch away and back in Nimble. Verify that the resulting float stays reachable, belongs to the intended Workspace and returns to its last floating frame without repeated moves or focus jumps. Quit BentoBox to end the comparison.
- [ ] Recover and release Nimble, then quit it normally and open the installed app again with login management off. Verify management is off, all fixtures are accounted for and no window remains parked after this cold start.

## Task 6. Check a real login and roll back

- [ ] With a clear journal and no competing manager, turn on **Start at login** in **Settings → General** and leave **Resume window management at login** off. Sign out of macOS and log back in. Match the Nimble job PID from `launchctl list` with the installed app's running process. Keep that evidence for each login trial. Expect management to remain disabled with the opt-in off reason in `loginManagementReason`. Record frames and focus for any disposable windows restored by macOS.
- [ ] Turn on **Resume window management at login**, then quit and open Nimble manually. Expect management to stay off. Sign out and log in again with the opt-in still on. Capture the first status before running any placement command. Expect `enabled: true`, `ownership: "manager"` and no refusal reason once launch settles. Open disposable fixtures as needed and switch Workspaces on each display. Record where they open, how they tile and which window takes focus. The login item must start the app for the positive and refusal cases.
- [ ] During the unopposed session, repeat your usual Workspace switches, sends and bar clicks with disposable windows. Record the duration and any unexpected frame or focus changes.
- [ ] Recover and release ownership before starting the competitor. Arrange a separate consented login with AeroSpace or yabai already running when Nimble's opted-in login item starts. Verify the startup order and record the competitor and `loginManagementReason`. Expect `enabled: false`, disabled ownership and no placement or new parked entries from Nimble. Record competitor-owned frames and focus separately. If launch order is unknown, record the refusal case as **Untested**.
- [ ] Run the rollback below and record the final frames, focus, journal and ownership. Leave the login management opt-in off pending the cutover decision.

### Roll back

1. While Nimble is reachable, choose **Bring all windows back** in its menu bar, run `nimble bring-all-back`, or use `nimble restore`. If recovery needs Accessibility access, restore it before retrying. Reconnect the original display or return a protected fixture to its normal Space and state if needed. If a competing manager blocks recovery, quit it and retry.
2. Verify `enabled: false` and disabled ownership, with no `recoveryPending` or `recoveryError`. Check the journal is clear and every fixture is accounted for. Record the final frames and focus. If a window is missing or recovery is still pending, stop the trial and file a blocker. Preserve the journal.
3. For the final rollback, turn off **Resume window management at login** and restore the original **Start at login** setting. Quit Nimble. Close the disposable fixtures and restore the saved configuration, native settings and display arrangement if you changed them. Once Nimble has released placement and the windows are back, re-enable the previous AeroSpace or other placement setup, its login item, and the original SketchyBar and BentoBox setup as applicable.

## Task 7. Record results and decide on cutover

Copy the table for each tested topology and identify it in the trial details. Use **Pass** only when the expected result was observed on that display and linked to real-Mac evidence from the installed build. Use **Fail** for a different result, and **Untested** for skipped or unavailable cases. Add a row for each substep where outcomes differ. A disconnected or absent display stays **Untested** unless the row records an observed removal or return for that display.

| Case | Laptop | HISENSE | SAMSUNG | Evidence, fallback reason or blocker |
| --- | --- | --- | --- | --- |
| 2. Focus-only switching, same-title windows and empty Workspace | Untested | Untested | Untested | |
| 2. Isolated switching and protected windows | Untested | Untested | Untested | |
| 2. Finder and Rider floats | Untested | Untested | Untested | |
| 2. OpenWhispr overlay | Untested | Untested | Untested | |
| 2. Excluded app and Bench (needs #105, #108) | Untested | Untested | Untested | |
| 3. Seven Workspaces and assignments (needs #106) | Untested | Untested | Untested | |
| 3. Layout and key setup (needs #107) | Untested | Untested | Untested | |
| 3. Keyboard, bar, bounded direct keys and wrapping Leader Cuts | Untested | Untested | Untested | |
| 3. Single and bulk sends across displays | Untested | Untested | Untested | |
| 3. Live UI edits, Spacing and Events (needs #106, #107) | Untested | Untested | Untested | |
| 3. Workspace enter and leave actions (needs #112) | Untested | Untested | Untested | |
| 4. Unplug and replug | Untested | Untested | Untested | |
| 4. System sleep and wake | Untested | Untested | Untested | |
| 4. Force quit and replay | Untested | Untested | Untested | |
| 4. Accessibility loss and recovery | Untested | Untested | Untested | |
| 4. Bring all windows back | Untested | Untested | Untested | |
| 4. Restore | Untested | Untested | Untested | |
| 5. Native edge tiling, Spaces and corner geometry | Untested | Untested | Untested | |
| 5. BentoBox on a float | Untested | Untested | Untested | |
| 5. Cold start after recovery | Untested | Untested | Untested | |
| 6. Login with opt-in off | Untested | Untested | Untested | |
| 6. Manual launch with opt-in on | Untested | Untested | Untested | |
| 6. Login with opt-in on and daily use | Untested | Untested | Untested | |
| 6. Login refusal with competing manager | Untested | Untested | Untested | |
| 6. Rollback to previous setup | Untested | Untested | Untested | |

Copy this record for each checkpoint:

```text
Case / timestamp / trial build:
Topology / affected displays / action:
Fixture / app / title / test label:
Before: frame / display / Space / Workspace / visibility / focus
After: frame / display / Space / Workspace / visibility / focus
After recovery: frame / display / Space / Workspace / visibility / focus
Requested and effective mode / ownership / reason:
Journal entries and pending counts before / after / after recovery:
Status, subscription, frame readings, screenshots and other evidence:
Verdict by display / blocker or reason untested:
```

**File a blocker for any failed safety case.** Stop the trial and recover if a window is lost, stranded, wrongly moved or focused, if the journal fails to clear, or if a permission or ownership guard fails. Link the blocker to #110 with the build, display arrangement, steps, expected and actual behaviour, evidence and rollback outcome.

Recommend cutover only after the required cases pass on each target display and daily topology, the evidence shows a successful rollback, and all safety blockers are resolved. Untested cases and simulated results cannot count as passes. Record the independent Opus High sign-off for the final PR head and for the issue's acceptance evidence before merge or closure.

- Final PR head, reviewer model, checks and verdict: ___
- Installed release SHA, acceptance evidence, reviewer model and verdict: ___
- Blocker links, decision and owner approval: ___
