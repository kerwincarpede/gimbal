# macOS Workspace recovery

The recovery spike is complete. The disposable prototype recovered two same-app, same-title fixtures after a manager force quit, after Accessibility access was revoked and restored, and while Mission Control was open. The third fixture stayed minimised throughout.

These results establish journalled recovery for the tested fixtures on the built-in display. They do not establish isolation for arbitrary apps. The prototype's off-screen move was clamped, and its window lookup failed during native fullscreen. These are limits of this prototype, not evidence that macOS desk management is impossible.

While Nimble manages windows on macOS, switching Workspaces hides the other Workspaces' windows in a display corner. There is no setting to turn this off. See [Hiding and recovery](window-manager-cli.md#hiding-and-recovery).

The release code can replay its existing `desk-recovery.json` journal. Each entry identifies one window by its window server number within the original app (PID, process start time and bundle ID). Its Accessibility identifier must still match, but sibling windows can share that identifier. A window with no identifier, as in Chromium and Electron apps such as Microsoft Edge, is recorded without one and must still have none when it is found again. Nimble never uses the title to choose between them. Recovery keeps an entry when this combination cannot be confirmed or the window has become protected. It drops a closed window only once the app instance has exited or live Accessibility and the window server both confirm the window is absent. It checks a fresh display arrangement and each restored window’s frame before clearing the journal. If displays start mirroring, new parking stops and recovery can use a drawable work area.

Release builds check the current display arrangement, window identity and recovery state before parking. A mirrored or inactive display, or a window whose identity can't be verified, is skipped and named in `workspaceFallbackReason`. When other displays touch both bottom corners of a display, windows hide in the less-blocked corner and a sliver may show. The prototype results below cover its own fixtures on the built-in display. Use the [macOS cutover test sheet](daily-driver-cutover.md) to record installed-release evidence for ordinary apps, duplicate titles, empty Workspaces, interruptions, recovery and display changes.

## Environment

Tests ran on 1 December 2026, on macOS 27.0.1 (26A434), with System Integrity Protection enabled. The only online display was the internal Retina panel, with a logical desktop of 2056 × 1329 points and mirroring off.

The fixture and probe live on the disposable local branch `feature/55-disposable-ax-probe`, outside release inputs. The separately bundled probe reported Accessibility granted and Screen Recording denied before the trials. It used public Accessibility APIs, not screen capture. Rebuilding the ad-hoc probe required a fresh Accessibility grant; the same build was then used throughout the completed trial sequence.

AeroSpace was paused before opening each fixture session and re-enabled after closing the disposable windows. JankyBorders remained running. Stage Manager was off, and its control was disabled because **Displays have separate Spaces** was off. That setting was not changed.

## Fixture and journal

Three windows in one app shared the title `Desk recovery fixture`. Each had an explicit Accessibility identifier and a different visible label. The third started minimised. The fixture logged its own geometry and minimised state independently of the probe.

The long-running probe wrote a separate journal for each visible window before moving either. Each journal held the fixture PID, bundle ID, explicit window identifier, original bounds and original display ID. Recovery required the same fixture process and a unique identifier match; it did not guess from titles or modify minimised windows. This does not prove identity recovery for ordinary apps that omit identifiers or for a relaunched target app.

Initial AppKit frames, in points with a bottom-left origin:

| Fixture | Original frame | State |
| --- | --- | --- |
| `fixture-a` | `(60, 90, 320, 232)` | Visible |
| `fixture-b` | `(110, 130, 320, 232)` | Visible |
| `user-minimised` | `(160, 170, 320, 232)` | Minimised |

The corresponding Accessibility origins, with a top-left origin, were `(60, 1007)`, `(110, 967)` and `(160, 927)`.

## Results

| Trial | Observation | Verdict |
| --- | --- | --- |
| Off-screen parking request | Requested x = -384 for each visible fixture. macOS clamped each to x = -280, leaving 40 points on screen. The probe recorded the mismatch. | This parking technique did not fully hide the fixtures. |
| Manager force quit and relaunch | After journalling and moving both fixtures, the live probe was killed with `SIGKILL`. A fresh process read both journals and restored the exact original frames. The independent fixture log matched, and the third window stayed minimised. | Recovery passed for the two displaced fixtures, not fully hidden windows. |
| Accessibility revoked and restored | Access was revoked while the probe was alive. A new preflight reported Accessibility denied and Screen Recording denied. After killing the probe, recovery was refused without moving the fixtures. Access was restored to the same build; a fresh recovery process restored both original frames. | Permission-loss recovery passed on the original display. |
| Mission Control | The Dock's Accessibility tree confirmed that Mission Control was open. The probe was force-quit and relaunched for recovery while that mode was open. Both original frames and the minimised state were recovered. | Recovery passed in this configuration. |
| Native fullscreen | The fixture confirmed `fixture-a` was fullscreen. After the probe was force-quit, recovery failed with `Missing or ambiguous fixture identifier: fixture-b`. It did not fall back to a title match. After exiting fullscreen, recovery restored both exact original frames. | Recovery failed during fullscreen and passed after leaving it. |
| JankyBorders | It remained running during the completed trials above. | No additional recovery failure was observed in those trials. |

The initial one-shot trial also restored a clamped fixture, but that result alone was not force-quit evidence. The later long-running trial above supplied the actual `SIGKILL` test.

## Coverage limits

- System sleep and wake were not tested. Scheduling an automatic wake required administrator authorisation, which was not supplied. Display sleep was not substituted for system sleep.
- Adjacent displays, mirroring, unplugging the original display and recovery onto another display were not tested: only the built-in display was connected.
- Stage Manager was not tested because enabling its prerequisite would require changing the session configuration. No logout was performed.
- A synthetic stale-bounds fallback test was prepared but not run. It is not hardware-unplug evidence.

Testing stopped at the operator's request. These omissions are recorded coverage limits, not requests for another session or blockers to finishing this spike. No broader recovery guarantee follows from the completed trials.

## Reproducing the completed trials

Build the disposable fixture and long-running probe, grant only Accessibility to the probe, and confirm SIP is enabled. Pause competing placement management before opening fixture windows. Retain a separate journal directory per trial.

1. Launch `parkhold FIXTURE_PID JOURNAL_DIRECTORY --controlled-session`. Check both original journals, both observed moves and the probe's holding PID. A successful setter does not prove off-screen parking: compare requested and observed bounds.
2. Send `SIGKILL` only to that probe PID, leaving the fixture alive. Launch a fresh probe with `restoreall FIXTURE_PID JOURNAL_DIRECTORY --controlled-session`. Compare both restored frames and the third window's minimised state with the fixture's independent log.
3. For permission loss, revoke the probe's Accessibility access after journalling. Confirm recovery is refused while access is denied, restore access to the same build, and retry from the original journals.
4. For Mission Control, confirm that mode is active before killing the probe and requesting recovery. For native fullscreen, record recovery both during fullscreen and after leaving it. Do not replace a missing identifier with a title guess.
5. Close only the disposable fixture and restore the competing manager's original state.

The completed local run's machine-readable results are retained under `.playwright-mcp/DeskLab2/run-ec4993a2/results.json` in the disposable worktree, alongside the individual probe logs. Generated binaries and raw session artifacts are not part of this PR or any release.
