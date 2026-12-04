import { getCurrentWindow } from "@tauri-apps/api/window";
import { useEffect, useRef, useState, type CSSProperties } from "react";
import "@fontsource-variable/geist";
import "@fontsource-variable/geist-mono";
import { Icon } from "../app/icons";
import { liveWorkspaces } from "../live-workspaces/api";
import { BAR_FOCUS_EVENT, BAR_RESIGNED_EVENT, BAR_STATE_EVENT, barClose, barOpenWorkspaces, barPanelClose, barPanelOpen, barRelease, barState, type BarPanelId, type BarState } from "./api";
import { AppleWidget } from "./menus/AppleWidget";
import { appleRequest, menus, type AppleItem } from "./menus/api";
import { PanelHost } from "./panels/PanelHost";
import { moveFocus } from "./keyboard";
import { SystemReadings, SystemWidget } from "./system/SystemWidget";
import { WorkspaceButton } from "./WorkspaceButtons";
import { limitSlots, splitSlots, workspaceSlots } from "./workspaces";
import { widgetGroups } from "./widgets";
import "./bar.css";

const WIDGET_AND_WORKSPACE_STOPS = "nav .bar-slot, .bar-apple, .bar-system-reading";

/** A bar lives in its own webview and only updates when Rust sends new state. */
export default function BarWindow() {
  return (
    <SystemReadings>
      <Bar />
    </SystemReadings>
  );
}

function Bar() {
  const [state, setState] = useState<BarState | null>(null);
  const [failure, setFailure] = useState<string | null>(null);
  // Set while `bar-focus` has the keyboard, so the white outline shows only then.
  const [keyboard, setKeyboard] = useState(false);
  const bar = useRef<HTMLElement>(null);
  const [panelTrigger, setPanelTrigger] = useState<HTMLButtonElement | null>(null);
  const panel = state?.panel;
  const changingPanel = useRef(false);
  const run = (action: Promise<unknown>) => {
    setFailure(null);
    void action.catch((error: unknown) => setFailure(String(error)));
  };
  const openWorkspaces = () => run(barOpenWorkspaces());
  const changePanel = (action: () => Promise<unknown>) => {
    if (changingPanel.current) return;
    changingPanel.current = true;
    run(action().finally(() => { changingPanel.current = false; }));
  };
  const closePanel = () => changePanel(barPanelClose);
  const togglePanel = (id: BarPanelId, trigger: HTMLButtonElement) => changePanel(() => {
    if (panel?.id === id) return barPanelClose();
    setPanelTrigger(trigger);
    return barPanelOpen(id);
  });
  const toggleOverview = (trigger: HTMLButtonElement) => togglePanel("overview", trigger);
  const switchTo = (name: string) => run(liveWorkspaces({ kind: "manage", action: { switch: name } }));

  const switchFromOverview = (name: string) => changePanel(async () => {
    await barPanelClose();
    await liveWorkspaces({ kind: "manage", action: { switch: name } });
  });

  // Closes the panel first, so macOS gets the keyboard back before the item runs.
  const runApple = (item: AppleItem) => changePanel(async () => {
    await barPanelClose();
    await menus(appleRequest(item));
  });

  const stops = (includeWidgets: boolean) => Array.from(bar.current?.querySelectorAll<HTMLButtonElement>(
    includeWidgets ? WIDGET_AND_WORKSPACE_STOPS : "nav .bar-slot",
  ) ?? []);
  const leave = () => {
    setKeyboard(false);
    // The outline belongs to keyboard mode, so no slot keeps focus after it.
    if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
    void barRelease().catch(() => {});
  };
  const onKeyDown = (event: globalThis.KeyboardEvent) => {
    if (event.key === "Escape") {
      event.preventDefault();
      if (panel) closePanel();
      else leave();
      return;
    }
    if (panel) return;
    const active = document.activeElement;
    const buttons = stops(event.key === "Tab" || Boolean(active?.matches(".bar-apple, .bar-system-reading")));
    const index = buttons.findIndex((button) => button === active);
    if (event.key === "Enter" || event.key === " ") {
      if (index >= 0) {
        event.preventDefault();
        buttons[index].click();
        if (!buttons[index].hasAttribute("data-panel-trigger")) leave();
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
    if (!keyboard && !panel) return;
    // Keys go to the document, so Escape works even when no slot has focus.
    document.addEventListener("keydown", onKeyDown);
    return () => document.removeEventListener("keydown", onKeyDown);
  });

  useEffect(() => {
    if (!panel) return;
    const onPointerDown = (event: PointerEvent) => {
      if (event.target instanceof Element && !event.target.closest(".bar-panel, [data-panel-trigger]")) {
        closePanel();
      }
    };
    document.addEventListener("pointerdown", onPointerDown);
    return () => document.removeEventListener("pointerdown", onPointerDown);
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
      if (document.activeElement?.closest(".bar-panel")) return;
      const buttons = Array.from(bar.current?.querySelectorAll<HTMLButtonElement>(WIDGET_AND_WORKSPACE_STOPS) ?? []);
      (buttons.find((button) => button.hasAttribute("aria-current")) ?? buttons[0])?.focus();
    });
    // Rust has already released the keyboard, so only the page's own state resets.
    const resigned = getCurrentWindow().listen(BAR_RESIGNED_EVENT, () => {
      if (disposed) return;
      setKeyboard(false);
      if (document.activeElement instanceof HTMLElement && document.activeElement.matches(".bar-slot")) {
        document.activeElement.blur();
      }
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
    <WorkspaceButton
      key={`workspace:${slot.workspace.name}`}
      slot={slot}
      onSwitch={switchTo}
      onOverview={toggleOverview}
      overviewOpen={panel?.id === "overview"}
    />
  ));
  if (overflow) {
    buttons.push(
      <button key="overflow" type="button" className="bar-slot bar-overflow"
        aria-label={`${overflow} more Workspaces`} aria-haspopup="dialog" aria-expanded={panel?.id === "overview"}
        data-panel-trigger onClick={(event) => toggleOverview(event.currentTarget)}>
        +{overflow}
      </button>,
    );
  }
  const [left, right] = splitSlots(buttons, notched);
  const geometry = {
    "--bar-height": `${Math.max(32, display.notchHeight)}px`,
    "--bar-camera-width": `${display.notchWidth}px`,
    "--bar-camera-offset": `${display.notchOffset}px`,
  } as CSSProperties;
  const groups = widgetGroups(display.widgets);
  // Keep a System entry point on narrow displays when only Memory is enabled.
  const memoryIconOnly = display.narrow && !groups.right.includes("cpu");
  const widget = (id: string) => {
    if (id === "cpu" || (id === "memory" && (!display.narrow || memoryIconOnly))) {
      return (
        <SystemWidget key={id} kind={id}
          iconOnly={id === "memory" && memoryIconOnly} expanded={panel?.id === "system"}
          onClick={(event) => togglePanel("system", event.currentTarget)} />
      );
    }
    if (id === "apple") {
      return <AppleWidget key={id} expanded={panel?.id === "apple"} onClick={(event) => togglePanel("apple", event.currentTarget)} />;
    }
    if (id !== "workspaces") return null;
    return (
      <nav key={id} data-panel-owner aria-label="Workspaces" className={`bar-centre${notched ? " bar-split" : ""}`}>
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

  const detail = panel && (panel.id !== "overview" || workspaces.managing) && (
    <PanelHost
      key={panel.session}
      panel={panel}
      displayId={display.id}
      layout={display.layout}
      trigger={panelTrigger}
      onSwitch={switchFromOverview}
      onApple={runApple}
    />
  );

  if (rail) {
    return (
      <main ref={bar} className={className} style={geometry} data-keyboard={keyboard || undefined}>
        <div className="bar-rail-top" data-panel-owner>
          {groups.left.map(widget)}
          {open}
        </div>
        <hr className="bar-divider" />
        <div className="bar-rail-middle">{groups.centre.map(widget)}</div>
        <div className="bar-rail-bottom" data-panel-owner>
          {problem}
          {groups.right.map(widget)}
          {close}
        </div>
        {detail}
      </main>
    );
  }
  return (
    <main ref={bar} className={className} style={geometry} data-keyboard={keyboard || undefined}>
      <div className="bar-leading" data-panel-owner>
        {groups.left.map(widget)}
        {open}
        {problem}
      </div>
      {groups.centre.map(widget)}
      <div className="bar-trailing" data-panel-owner>
        {groups.right.map(widget)}
        {close}
      </div>
      {detail}
    </main>
  );
}
