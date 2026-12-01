# Controlled fixture run

Build with `sh experiments/build.sh`. It prints a temporary directory with DeskProbe.app and Fixture.app. Keep the same probe build throughout a run so its macOS privacy identity stays stable. Run each command with `lab` set to the printed directory.

1. Confirm SIP is enabled with `csrutil status`. Obtain agreement to pause any competing tiler and record its original state. Record the macOS build and display arrangement before opening fixture windows.
2. Add DeskProbe.app to Accessibility. Leave its Screen Recording permission disabled. Launch the bundled probe with `open -n -W --stdout "$lab/preflight" "$lab/DeskProbe.app" --args preflight` and read the output. Require AX trusted and Screen Recording denied.
3. Open Fixture.app with `open --stdout "$lab/observed" "$lab/Fixture.app"`. Its two labelled visible windows have the same title. A third starts minimised. Record the PID of this exact instance and check its log.
4. Use one previously unused journal path per window. For example, with `pid` set to the fixture PID, run `open -n -W --stdout "$lab/a-out" --stderr "$lab/a-err" "$lab/DeskProbe.app" --args park "$pid" fixture-a "$lab/a.json" --controlled-session`. Inspect output, error and independent fixture geometry. macOS may clamp the requested off-screen position. A journal or successful AX setter alone does not demonstrate parking. If the window stayed visible, record where it landed. Stop that trial and restore its original position.
5. Restore with the same invocation, replacing `park` with `restore` and using fresh output paths. Verify each window's label, bounds, reachable area and the third window's minimised state. Quit only the test fixture at the end and restore the original tiler state. If permission is lost, the operator can quit the disposable fixture from Activity Monitor.

The one-shot probe tests cold-start journal lookup. A clean exit between invocations does not simulate a force quit during a move. The explicitly assigned fixture identifiers test the available-identifier case only. The built-in display trial cannot establish behaviour with another display attached.
