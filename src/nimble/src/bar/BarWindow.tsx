import { getCurrentWindow } from "@tauri-apps/api/window";
import { useEffect, useRef, useState, type CSSProperties } from "react";
import "@fontsource-variable/geist";
import "@fontsource-variable/geist-mono";
import { Icon } from "../app/icons";
import { liveWorkspaces } from "../live-workspaces/api";
import { BAR_FOCUS_EVENT, BAR_RESIGNED_EVENT, BAR_STATE_EVENT, BAR_WING_FOLD_EVENT, barClose, barOpenWorkspaces, barPanelClose, barPanelOpen, barRelease, barState, type BarPanelId, type BarState } from "./api";
import { CentreWing } from "./centre-wing/CentreWing";
import { stopDisplayAwake } from "./device/api";
import { DeviceWidget } from "./device/DeviceWidget";
import { DeviceReadings } from "./device/deviceReadings";
import { DisplayAwakeCup } from "./device/DisplayAwake";
import { DeviceReadingsContext, useDeviceSubscription } from "./device/useDeviceReading";
import { menus, type AppRequest } from "./menus/api";
import { FrontAppWidget } from "./menus/FrontAppWidget";
import { PanelHost } from "./panels/PanelHost";
import { moveFocus } from "./keyboard";
import { AiUsageReadings, AiUsageWidget } from "./ai-usage/AiUsageWidget";
import { SystemReadings, SystemWidget } from "./system/SystemWidget";
import { WorkspaceButton } from "./WorkspaceButtons";
import { limitSlots, splitSlots, workspaceSlots } from "./workspaces";
import { widgetGroups } from "./widgets";
import "./bar.css";

const WIDGET_STOPS = ".bar-front-app, .bar-system-reading, .bar-ai-reading, .bar-device-widget, .bar-device-cup";
const FOCUS_STOPS = `nav .bar-slot, ${WIDGET_STOPS}`;

/** A bar lives in its own webview and only updates when Rust sends new state. */
export default function BarWindow() {
  // The Bar element is owned by SystemReadings so reading updates only render
  // the widgets and panel that consume their respective contexts.
  return (
    <DeviceProvider>
      <SystemReadings>
        <AiUsageReadings>
          <Bar />
        </AiUsageReadings>
      </SystemReadings>
    </DeviceProvider>
  );
}

function DeviceProvider({ children }: { children: React.ReactNode }) {
  const [readings] = useState(() => new DeviceReadings());
  useDeviceSubscription(readings);
  return <DeviceReadingsContext.Provider value={readings}>{children}</DeviceReadingsContext.Provider>;
}

function Bar() {
  const [state, setState] = useState<BarState | null>(null);
  const [fold, setFold] = useState<number | null>(null);
  const [failure, setFailure] = useState<string | null>(null);
  // Set while `bar-focus` has the keyboard, so the white outline shows only then.
  const [keyboard, setKeyboard] = useState(false);
  const bar = useRef<HTMLElement>(null);
  const [panelTrigger, setPanelTrigger] = useState<HTMLButtonElement | null>(null);
  const panel = state?.panel;
  // A bar window never takes focus, so WebKit can miss the pointer leaving
  // it. Hover shows only while the pointer has moved here since the panel
  // last changed, so another display's click cannot leave a slot lit.
  const panelSession = panel?.session ?? null;
  const [pointerSession, setPointerSession] = useState<number | null | undefined>(undefined);
  const hovering = pointerSession === panelSession;
  const pointerMoved = () => { if (!hovering) setPointerSession(panelSession); };
  const pointerLeft = () => setPointerSession(undefined);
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

  // Closes the panel first, so the app gets the keyboard back before it is hidden, quit or focused.
  const runApp = (request: AppRequest) => changePanel(async () => {
    await barPanelClose();
    await menus(request);
  });

  const stops = (includeWidgets: boolean) => Array.from(bar.current?.querySelectorAll<HTMLButtonElement>(
    includeWidgets ? FOCUS_STOPS : "nav .bar-slot",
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
    const buttons = stops(event.key === "Tab" || Boolean(active?.matches(WIDGET_STOPS)));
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
      if (event.target instanceof Element && !event.target.closest(".bar-panel, [data-panel-trigger], .bar-device-cup")) {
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
      const buttons = Array.from(bar.current?.querySelectorAll<HTMLButtonElement>(FOCUS_STOPS) ?? []);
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
    const folding = getCurrentWindow().listen<number>(BAR_WING_FOLD_EVENT, ({ payload }) => {
      if (!disposed) setFold(payload);
    });
    void Promise.all([subscription, folding]).then(() => disposed ? undefined : barState().then(update)).catch(() => {});
    return () => {
      disposed = true;
      void subscription.then((unlisten) => unlisten()).catch(() => {});
      void focus.then((unlisten) => unlisten()).catch(() => {});
      void resigned.then((unlisten) => unlisten()).catch(() => {});
      void folding.then((unlisten) => unlisten()).catch(() => {});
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
  const centreWing = display.layout === "centre-wing";
  const [left, right] = splitSlots(buttons, notched || centreWing);
  const geometry = {
    "--bar-height": `${Math.max(32, display.notchHeight)}px`,
    "--bar-camera-width": `${display.notchWidth}px`,
    "--bar-camera-offset": `${display.notchOffset}px`,
  } as CSSProperties;
  const groups = widgetGroups(display.widgets);
  // The Workspace showing on this display, which the front app panel lists the other apps of.
  const showing = workspaces.managing
    ? workspaces.rows.find((row) => row.showing && row.displayId === display.id)?.name ?? null
    : null;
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
    if (id === "ai") {
      return (
        <AiUsageWidget key={id} expanded={panel?.id === "aiUsage"}
          onClick={(event) => togglePanel("aiUsage", event.currentTarget)} />
      );
    }
    if (id === "battery" || id === "volume" || id === "clock") {
      return <DeviceWidget key={id} kind={id} showDate={!display.narrow && !rail}
        expanded={panel?.id === "device"} onOpen={(trigger) => togglePanel("device", trigger)} />;
    }
    if (id === "frontApp") {
      return state.frontApp && (
        <FrontAppWidget key={id} app={state.frontApp} iconOnly={display.narrow || rail} expanded={panel?.id === "frontApp"}
          onClick={(event) => togglePanel("frontApp", event.currentTarget)} />
      );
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
  const cup = <DisplayAwakeCup key="display-awake" onStop={() => run(stopDisplayAwake())} />;
  // The cup leads the battery wherever that widget is ordered. With no
  // battery widget it leads the other Device readings, so a held assertion
  // still shows on a Mac with no battery or with the widget off.
  const cupBefore = groups.right.includes("battery") ? "battery"
    : groups.right.find((id) => id === "volume" || id === "clock");
  const rightWidgets = cupBefore
    ? groups.right.flatMap((id) => id === cupBefore ? [cup, widget(id)] : [widget(id)])
    : [...groups.right.map(widget), cup];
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

  const detail = panel && (panel.id !== "overview" || workspaces.managing) && (panel.id !== "frontApp" || state.frontApp) && (
    <PanelHost
      key={panel.session}
      panel={panel}
      displayId={display.id}
      layout={display.layout}
      trigger={panelTrigger}
      onSwitch={switchFromOverview}
      front={{ app: state.frontApp, workspace: showing, onRun: runApp }}
    />
  );

  if (centreWing) {
    return (
      <main ref={bar} className={className} style={geometry} data-keyboard={keyboard || undefined}
        data-hover={hovering || undefined} onPointerMove={pointerMoved} onPointerLeave={pointerLeft}>
        <CentreWing
          leading={<div className="bar-leading">{open}{groups.left.map(widget)}{problem}</div>}
          trailing={<div className="bar-trailing">{rightWidgets}{close}</div>}
          workspaces={groups.centre.includes("workspaces") ? [
            workspaces.managing ? left : <span className="bar-status">Window management is off</span>,
            workspaces.managing && right,
          ] : null}
          notched={notched}
          limit={display.wingLimit ?? 1}
          presentation={state.wing}
          fold={fold}
        />
        {detail}
      </main>
    );
  }
  if (rail) {
    return (
      <main ref={bar} className={className} style={geometry} data-keyboard={keyboard || undefined}
        data-hover={hovering || undefined} onPointerMove={pointerMoved} onPointerLeave={pointerLeft}>
        <div className="bar-rail-top" data-panel-owner>
          {open}
          {groups.left.map(widget)}
        </div>
        <hr className="bar-divider" />
        <div className="bar-rail-middle">{groups.centre.map(widget)}</div>
        <div className="bar-rail-bottom" data-panel-owner>
          {problem}
          {rightWidgets}
          {close}
        </div>
        {detail}
      </main>
    );
  }
  return (
    <main ref={bar} className={className} style={geometry} data-keyboard={keyboard || undefined}
        data-hover={hovering || undefined} onPointerMove={pointerMoved} onPointerLeave={pointerLeft}>
      <div className="bar-leading" data-panel-owner>
        {open}
        {groups.left.map(widget)}
        {problem}
      </div>
      {groups.centre.map(widget)}
      <div className="bar-trailing-track">
        <div className="bar-trailing" data-panel-owner>
          {rightWidgets}
          {close}
        </div>
      </div>
      {detail}
    </main>
  );
}
