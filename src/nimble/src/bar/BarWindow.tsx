import { getCurrentWindow } from "@tauri-apps/api/window";
import { useEffect, useRef, useState, type CSSProperties } from "react";
import "@fontsource-variable/geist";
import "@fontsource-variable/geist-mono";
import { Icon } from "../app/icons";
import { liveWorkspaces } from "../live-workspaces/api";
import { BAR_FOCUS_EVENT, BAR_RESIGNED_EVENT, BAR_STATE_EVENT, barClose, barOpenWorkspaces, barRelease, barState, type BarState } from "./api";
import { moveFocus } from "./keyboard";
import { WorkspaceButton } from "./WorkspaceButtons";
import { limitSlots, splitSlots, workspaceSlots } from "./workspaces";
import { widgetGroups } from "./widgets";
import "./bar.css";

/** A bar lives in its own webview and only updates when Rust sends new state. */
export default function BarWindow() {
  const [state, setState] = useState<BarState | null>(null);
  const [failure, setFailure] = useState<string | null>(null);
  // Set while `bar-focus` has the keyboard, so the white outline shows only then.
  const [keyboard, setKeyboard] = useState(false);
  const bar = useRef<HTMLElement>(null);
  const run = (action: Promise<unknown>) => {
    setFailure(null);
    void action.catch((error: unknown) => setFailure(String(error)));
  };
  const openWorkspaces = () => run(barOpenWorkspaces());
  const switchTo = (name: string) => run(liveWorkspaces({ kind: "manage", action: { switch: name } }));

  const stops = () => Array.from(bar.current?.querySelectorAll<HTMLButtonElement>("nav .bar-slot") ?? []);
  const leave = () => {
    setKeyboard(false);
    // The outline belongs to keyboard mode, so no slot keeps focus after it.
    if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
    void barRelease().catch(() => {});
  };
  const onKeyDown = (event: globalThis.KeyboardEvent) => {
    if (event.key === "Escape") {
      event.preventDefault();
      leave();
      return;
    }
    const buttons = stops();
    const index = buttons.findIndex((button) => button === document.activeElement);
    if (event.key === "Enter" || event.key === " ") {
      if (index >= 0) {
        event.preventDefault();
        buttons[index].click();
        leave();
      }
      return;
    }
    const next = moveFocus(index, buttons.length, event.key, event.shiftKey);
    if (next !== null) {
      event.preventDefault();
      buttons[next].focus();
    }
  };

  useEffect(() => {
    if (!keyboard) return;
    // Keys go to the document, so Escape works even when no slot has focus.
    document.addEventListener("keydown", onKeyDown);
    return () => document.removeEventListener("keydown", onKeyDown);
  });

  useEffect(() => {
    if (!keyboard) return;
    // Clicking away or another app taking the keyboard ends it.
    window.addEventListener("blur", leave);
    return () => window.removeEventListener("blur", leave);
  }, [keyboard]);

  useEffect(() => {
    let disposed = false;
    const update = (snapshot: BarState) => {
      if (!disposed) {
        setState((current) => !current || snapshot.revision > current.revision ? snapshot : current);
      }
    };
    // Subscribe first so a change during the initial read cannot be missed.
    const subscription = getCurrentWindow().listen<BarState>(BAR_STATE_EVENT, ({ payload }) => update(payload));
    const focus = getCurrentWindow().listen(BAR_FOCUS_EVENT, () => {
      if (disposed) return;
      setKeyboard(true);
      const buttons = Array.from(document.querySelectorAll<HTMLButtonElement>("nav .bar-slot"));
      (buttons.find((button) => button.hasAttribute("aria-current")) ?? buttons[0])?.focus();
    });
    // Rust has already released the keyboard, so only the page's own state resets.
    const resigned = getCurrentWindow().listen(BAR_RESIGNED_EVENT, () => {
      if (disposed) return;
      setKeyboard(false);
      if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
    });
    void subscription.then(() => disposed ? undefined : barState().then(update)).catch(() => {});
    return () => {
      disposed = true;
      void subscription.then((unlisten) => unlisten()).catch(() => {});
      void focus.then((unlisten) => unlisten()).catch(() => {});
      void resigned.then((unlisten) => unlisten()).catch(() => {});
    };
  }, []);

  if (!state) return null;
  const { display, workspaces } = state;
  const rail = display.layout === "rail-left" || display.layout === "rail-right";
  const notched = !rail && display.notchHeight > 0 && display.notchWidth > 0;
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
  const groups = widgetGroups(display.widgets);
  // Each widget the registry knows draws here. Later widgets add their own case.
  const widget = (id: string) => {
    if (id !== "workspaces") return null;
    return (
      <nav key={id} aria-label="Workspaces" className={`bar-centre${notched ? " bar-split" : ""}`}>
        <div className="bar-workspace-row">
          {workspaces.managing ? left : <span className="bar-status">{rail ? "Off" : "Window management is off"}</span>}
        </div>
        {notched && <div className="bar-workspace-row">{workspaces.managing && right}</div>}
      </nav>
    );
  };
  const open = (
    <button type="button" className="bar-slot bar-control" aria-label="Open Workspaces" title="Open Workspaces" onClick={openWorkspaces}>
      <Icon name="tiles" />
    </button>
  );
  const close = (
    <button type="button" className="bar-slot bar-control" title="Close Workspace bar" aria-label="Close Workspace bar" onClick={() => run(barClose())}>
      <Icon name="x" />
    </button>
  );
  const problem = failure && (
    <span className="bar-error" role="alert" title={failure}><Icon name="warn" /> {rail ? "" : failure}</span>
  );
  const className = `workspace-bar bar-${display.layout}${rail ? " bar-rail" : ""}${display.narrow ? " bar-narrow" : ""}`;

  if (rail) {
    return (
      <main ref={bar} className={className} style={geometry} data-keyboard={keyboard || undefined}>
        <div className="bar-rail-top">
          {open}
          {groups.left.map(widget)}
        </div>
        <hr className="bar-divider" />
        <div className="bar-rail-middle">{groups.centre.map(widget)}</div>
        <div className="bar-rail-bottom">
          {problem}
          {groups.right.map(widget)}
          {close}
        </div>
      </main>
    );
  }
  return (
    <main ref={bar} className={className} style={geometry} data-keyboard={keyboard || undefined}>
      <div className="bar-leading">
        {open}
        {groups.left.map(widget)}
        {problem}
      </div>
      {groups.centre.map(widget)}
      <div className="bar-trailing">
        {groups.right.map(widget)}
        {close}
      </div>
    </main>
  );
}
