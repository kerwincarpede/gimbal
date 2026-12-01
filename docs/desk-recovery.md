# macOS desk recovery

Keep off-screen window parking disabled. Use visible tiling and focus-only desks. As of 1 December 2026, no controlled hardware session has established that Nimble can recover every parked window.

## Preflight on 1 December 2026

The test-window fixture and Accessibility probe built on the disposable local branch `feature/55-disposable-ax-probe`. The Mac ran macOS 27.0.1 (26A434) with System Integrity Protection enabled. Its only online display was the internal 3456 × 2234 panel, with mirroring off. AeroSpace and JankyBorders were running.

The shell had both Accessibility and Screen Recording permission. The separately bundled probe had neither. The operator was asked to grant Accessibility to the probe while leaving Screen Recording disabled. Preflight ended before any windows moved. Window identity, restored bounds and minimised state therefore remain unverified.

| Configuration or event | Recovery evidence |
| --- | --- |
| Single display, sleep and wake | Untested |
| Adjacent displays, then unplug the original display | Untested |
| Mirrored displays | Untested |
| Mission Control, Stage Manager and native fullscreen | Untested in each mode |
| JankyBorders active | Untested |
| Manager force quit and relaunch with identically titled windows | Untested |
| Accessibility permission revoked and restored | Untested |

## Reproducing a recovery check

Arrange a controlled session with disposable windows and pause competing window managers. Keep the prototype on a disposable branch. Use public Accessibility APIs with System Integrity Protection enabled and Screen Recording permission disabled.

Open two windows in the same app with identical titles and distinguishable contents. Minimise a third window yourself. Record the macOS version, display arrangement, visible bounds of each test window and which window is minimised. Park the two visible windows, force quit the prototype, relaunch it and request recovery. Identify each window by its contents when checking the result. The prototype must recover each window without guessing from its title and leave the third window minimised.

Repeat the check for each event or mode above. For the permission check, revoke Accessibility access after parking and restore it before requesting recovery. Record the exact sequence, final bounds and display for each window. Check that each window is reachable on its original display, or on a connected display when the original is absent. A stranded window or ambiguous match rules out parking for that configuration. Leave unavailable configurations marked untested.
