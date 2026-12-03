import { getCurrentWindow } from "@tauri-apps/api/window";
import { useEffect, useState, type CSSProperties } from "react";
import "@fontsource-variable/geist";
import "@fontsource-variable/geist-mono";
import { Icon } from "../app/icons";
import { liveWorkspaces } from "../live-workspaces/api";
import { BAR_STATE_EVENT, barClose, barOpenWorkspaces, barState, type BarState } from "./api";
import { WorkspaceButton } from "./WorkspaceButtons";
import { limitSlots, splitSlots, workspaceSlots } from "./workspaces";
import "./bar.css";

/** A bar lives in its own webview and only updates when Rust sends new state. */
export default function BarWindow() {
  const [state, setState] = useState<BarState | null>(null);
  const [failure, setFailure] = useState<string | null>(null);
  const run = (action: Promise<unknown>) => {
    setFailure(null);
    void action.catch((error: unknown) => setFailure(String(error)));
  };
  const openWorkspaces = () => run(barOpenWorkspaces());
  const switchTo = (name: string) => run(liveWorkspaces({ kind: "manage", action: { switch: name } }));

  useEffect(() => {
    let disposed = false;
    const update = (snapshot: BarState) => {
      if (!disposed) {
        setState((current) => !current || snapshot.revision > current.revision ? snapshot : current);
      }
    };
    // Subscribe first so a change during the initial read cannot be missed.
    const subscription = getCurrentWindow().listen<BarState>(BAR_STATE_EVENT, ({ payload }) => update(payload));
    void subscription.then(() => disposed ? undefined : barState().then(update)).catch(() => {});
    return () => {
      disposed = true;
      void subscription.then((unlisten) => unlisten()).catch(() => {});
    };
  }, []);

  if (!state) return null;
  const { display, workspaces } = state;
  const notched = display.notchHeight > 0 && display.notchWidth > 0;
  const slots = workspaceSlots(workspaces.rows, display.id);
  const visible = limitSlots(slots);
  const overflow = slots.length - visible.length;
  const buttons = visible.map((slot) => (
    <WorkspaceButton key={`workspace:${slot.workspace.name}`} slot={slot} onSwitch={switchTo} />
  ));
  if (overflow) {
    buttons.push(
      <button key="overflow" type="button" className="bar-slot bar-overflow" aria-label={`${overflow} more Workspaces`} onClick={openWorkspaces}>
        +{overflow}
      </button>,
    );
  }
  const [left, right] = splitSlots(buttons, notched);
  const geometry = {
    "--bar-camera-width": `${display.notchWidth}px`,
    "--bar-camera-offset": `${display.notchOffset}px`,
  } as CSSProperties;

  return (
    <main className={`workspace-bar ${notched ? "bar-wings" : "bar-full"}`} style={geometry}>
      <div className="bar-leading">
        <button type="button" className="bar-slot bar-control" aria-label="Open Workspaces" title="Open Workspaces" onClick={openWorkspaces}>
          <Icon name="tiles" />
        </button>
        {failure && <span className="bar-error" role="alert" title={failure}><Icon name="warn" /> {failure}</span>}
      </div>
      <nav aria-label="Workspaces" className={`bar-centre${notched ? " bar-split" : ""}`}>
        <div className="bar-workspace-row">
          {workspaces.managing ? left : <span className="bar-status">Window management is off</span>}
        </div>
        {notched && <div className="bar-workspace-row">{workspaces.managing && right}</div>}
      </nav>
      <div className="bar-trailing">
        <button type="button" className="bar-slot bar-control" title="Close Workspace bar" aria-label="Close Workspace bar" onClick={() => run(barClose())}>
          <Icon name="x" />
        </button>
      </div>
    </main>
  );
}
