# macOS desk recovery

Keep off-screen window parking disabled. Use visible tiling and focus-only desks. In the controlled single-display trial on 1 December 2026, macOS clamped the parking request, leaving part of the fixture window visible. Restoring that window worked, but this does not establish recovery of parked windows.

## Preflight on 1 December 2026

The test-window fixture and Accessibility probe built on the disposable local branch `feature/55-disposable-ax-probe`. The Mac ran macOS 27.0.1 (26A434) with System Integrity Protection enabled. Its only online display was the internal 3456 × 2234 panel, with mirroring off. AeroSpace and JankyBorders were running.

The shell had both Accessibility and Screen Recording permission. The separately bundled probe initially had neither. After the operator granted Accessibility, the bundled probe reported `AX trusted: true` and `Screen Recording granted: false`. The probe used public Accessibility APIs only; its binary remains outside the documentation PR and release inputs.

## Controlled fixture trial

The operator confirmed availability and permission to pause AeroSpace. `aerospace enable off --fail-if-noop` succeeded before the fixture opened. AeroSpace was re-enabled after restoring and closing the disposable fixture. JankyBorders remained running.

The fixture created three same-app, same-title windows with explicit Accessibility identifiers and different labels. The third started minimised. Its own log recorded these AppKit frames in points, using a bottom-left origin:

| Window | Before | After parking request | After restore |
| --- | --- | --- | --- |
| `fixture-a` | `(60, 90, 320, 232)` | `(-280, 90, 320, 232)` | `(60, 90, 320, 232)` |
| `fixture-b` | `(110, 130, 320, 232)` | Unchanged | Unchanged |
| `user-minimised` | `(160, 170, 320, 232)`, minimised | Unchanged, minimised | Unchanged, minimised |

The journal recorded `fixture-a` at Accessibility bounds `(60, 1007, 320, 232)`, using a top-left origin. The probe requested x = -384, but macOS placed it at x = -280, leaving 40 points on screen. The probe correctly reported `Move not confirmed. Retain journal for recovery.` A fresh invocation read the journal, matched the explicit identifier rather than the title, and restored the original bounds on the built-in display.

The trial stopped at this failed parking precondition. It did not park the second window or simulate a force quit during a move. Restoration after a clean one-shot probe exit is not force-quit recovery. Explicit fixture identifiers do not establish identity for ordinary apps that omit them. No Accessibility revocation or display changes were attempted.

| Configuration or event | Recovery evidence |
| --- | --- |
| Single display, sleep and wake | Untested |
| Adjacent displays, then unplug the original display | Untested |
| Mirrored displays | Untested |
| Mission Control, Stage Manager and native fullscreen | Untested in each mode |
| JankyBorders active | Clamped move and cold-invocation restore observed on the built-in display only; isolated-desk recovery unverified |
| Manager force quit and relaunch with identically titled windows | Untested |
| Accessibility permission revoked and restored | Untested |

## Reproducing a recovery check

Arrange a controlled session with disposable windows and pause competing window managers. Keep the prototype on a disposable branch. Use public Accessibility APIs with System Integrity Protection enabled and Screen Recording permission disabled.

Open two windows in the same app with identical titles and distinguishable contents. Minimise a third window yourself. Record the macOS version, display arrangement, visible bounds of each test window and which window is minimised. Park the two visible windows, force quit the prototype, relaunch it and request recovery. Identify each window by its contents when checking the result. The prototype must recover each window without guessing from its title and leave the third window minimised.

Repeat the check for each event or mode above. For the permission check, revoke Accessibility access after parking and restore it before requesting recovery. Record the exact sequence, final bounds and display for each window. Check that each window is reachable on its original display, or on a connected display when the original is absent. A stranded window or ambiguous match rules out parking for that configuration. Leave unavailable configurations marked untested.
