import { getCurrentWindow } from "@tauri-apps/api/window";
import { useEffect, useLayoutEffect, useRef, useState, type CSSProperties } from "react";
import "@fontsource-variable/geist";
import "@fontsource-variable/geist-mono";
import { Icon } from "../app/icons";
import { liveWorkspaces } from "../live-workspaces/api";
import { BAR_FOCUS_EVENT, BAR_PARKED_EVENT, BAR_POINTER_LEFT_EVENT, BAR_RESIGNED_EVENT, BAR_STATE_EVENT, BAR_WING_FOLD_EVENT, barFocusPass, barPanelClose, barPanelOpen, barRelease, barState, type BarFocusStart, type BarPanelId, type BarState } from "./api";
import { CentreWing } from "./centre-wing/CentreWing";
import { stopDisplayAwake } from "./device/api";
import { DeviceWidget } from "./device/DeviceWidget";
import { DeviceReadings } from "./device/deviceReadings";
import { DisplayAwakeCup } from "./device/DisplayAwake";
import { DeviceReadingsContext, useDeviceSubscription } from "./device/useDeviceReading";
import { FrontAppWidget } from "./front-app/FrontAppWidget";
import { PanelHost } from "./panels/PanelHost";
import { moveFocus, stepsOut } from "./keyboard";
import { AiUsageReadings, AiUsageWidget } from "./ai-usage/AiUsageWidget";
import { SystemReadings, SystemWidget } from "./system/SystemWidget";
import { WorkspaceButton } from "./WorkspaceButtons";
import { limitSlots, splitSlots, workspaceSlots } from "./workspaces";
import { widgetGroups } from "./widgets";
import { capsuleGroups } from "./capsules";
import { capsuleRow, presetValues } from "./preset";
import { presetStyle } from "./presetStyle";
import { useGlass } from "./glass";
import { closeIntoCapsule, useMarkerGlide } from "./barMotion";
import { HOVER_CLOSE_MS, HOVER_OPEN_MS, HOVER_SWITCH_MS, hoverPanel } from "./hover";
import "./bar.css";
import "./motion.css";

const WIDGET_STOPS = ".bar-system-reading, .bar-ai-reading, .bar-device-widget, .bar-device-cup";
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
  // A parked window keeps its webview, so its page renders nothing until Rust sends it a state again.
  const [parked, setParked] = useState(false);
  const [failure, setFailure] = useState<string | null>(null);
  // Set while `bar-focus` has the keyboard, so the white outline shows only then.
  const [keyboard, setKeyboard] = useState(false);
  // Set while the keyboard passes to this display's other window, so this
  // window's blur does not give the keyboard back to the app in front.
  const passing = useRef(false);
  const bar = useRef<HTMLElement>(null);
  const [panelTrigger, setPanelTrigger] = useState<HTMLButtonElement | null>(null);
  const panel = state?.panel;
  // The active preset's look and motion, read before the first state arrives too.
  const active = presetValues(state?.display.preset);
  const capsuleMotion = state?.display.layout === "capsules" || state?.display.layout === "notch-tab";
  // A rail and its notch tab share one keyboard order: the tab's Workspaces,
  // then the rail's readings.
  const paired = state?.display.layout === "notch-tab" || state?.display.layout === "rail-left" || state?.display.layout === "rail-right";
  // A bar window never takes focus, so WebKit can miss the pointer leaving
  // it. Hover shows only while the pointer has moved here since the panel
  // last changed, so another display's click cannot leave a slot lit.
  const panelSession = panel?.session ?? null;
  const [pointerSession, setPointerSession] = useState<number | null | undefined>(undefined);
  const hovering = pointerSession === panelSession;
  const changingPanel = useRef(false);
  const leaveForHoverRef = useRef(() => {});
  const cancelHoverRef = useRef(() => {});
  // Readings open their panel when the pointer rests on them. A panel opened
  // that way closes once the pointer leaves it and its reading; a click on
  // the reading keeps it open.
  const openPanel = useRef(panel);
  const openedByHover = useRef(false);
  const hoverTimer = useRef<{ key: string; timer: number } | null>(null);
  const cancelHover = () => {
    if (hoverTimer.current) window.clearTimeout(hoverTimer.current.timer);
    hoverTimer.current = null;
  };
  const scheduleHover = (key: string, delay: number, action: () => void) => {
    if (hoverTimer.current?.key === key) return;
    cancelHover();
    hoverTimer.current = { key, timer: window.setTimeout(() => { hoverTimer.current = null; action(); }, delay) };
  };
  const openOnHover = (id: BarPanelId, trigger: HTMLButtonElement) => {
    if (!trigger.isConnected || openPanel.current?.id === id) return;
    if (changingPanel.current) {
      scheduleHover(`open:${id}`, 50, () => openOnHover(id, trigger));
      return;
    }
    openedByHover.current = true;
    setPanelTrigger(trigger);
    changePanel(() => barPanelOpen(id, true));
  };
  const closeOnLeave = () => {
    if (!openedByHover.current || !openPanel.current) return;
    if (changingPanel.current) {
      scheduleHover("close", 50, closeOnLeave);
      return;
    }
    openedByHover.current = false;
    changePanel(closeFromBar);
  };
  const leaveForHover = () => {
    if (openedByHover.current && openPanel.current) scheduleHover("close", HOVER_CLOSE_MS, closeOnLeave);
    else cancelHover();
  };
  const hoverMoved = (target: EventTarget | null) => {
    if (keyboard) return;
    if (target instanceof Element && target.closest(".bar-panel")) {
      cancelHover();
      return;
    }
    const reading = hoverPanel(target);
    const open = openPanel.current;
    if (!reading) {
      leaveForHover();
      return;
    }
    if (open?.id === reading.id) cancelHover();
    else if (open?.id !== "overview") {
      scheduleHover(`open:${reading.id}`, open ? HOVER_SWITCH_MS : HOVER_OPEN_MS, () => openOnHover(reading.id, reading.trigger));
    }
  };
  // Timers and Rust's events read the latest panel and handlers.
  useLayoutEffect(() => {
    openPanel.current = panel;
    leaveForHoverRef.current = leaveForHover;
    cancelHoverRef.current = cancelHover;
  });
  const pointerMoved = (event: React.PointerEvent) => {
    if (!hovering) setPointerSession(panelSession);
    hoverMoved(event.target);
  };
  const pointerLeft = () => {
    setPointerSession(undefined);
    leaveForHover();
  };
  const run = (action: Promise<unknown>) => {
    setFailure(null);
    void action.catch((error: unknown) => setFailure(String(error)));
  };
  const changePanel = (action: () => Promise<unknown>) => {
    if (changingPanel.current) return;
    changingPanel.current = true;
    run(action().finally(() => { changingPanel.current = false; }));
  };
  // Capsule panels shrink back into their capsule before the window closes them.
  const closeFromBar = () => {
    const shrinking = capsuleMotion ? closeIntoCapsule(bar.current, active.speed) : null;
    return shrinking ? shrinking.then(barPanelClose) : barPanelClose();
  };
  const closePanel = () => changePanel(closeFromBar);
  // Escape gives focus back to the reading that opened the panel.
  const closePanelToTrigger = () => {
    const trigger = panelTrigger;
    changePanel(() => closeFromBar().then(() => {
      if (trigger?.isConnected) trigger.focus({ preventScroll: true });
    }));
  };
  const togglePanel = (id: BarPanelId, trigger: HTMLButtonElement) => {
    cancelHover();
    // A click on the reading whose panel opened on hover keeps it open.
    if (panel?.id === id && openedByHover.current) {
      openedByHover.current = false;
      return;
    }
    openedByHover.current = false;
    changePanel(() => {
      if (panel?.id === id) return closeFromBar();
      setPanelTrigger(trigger);
      return barPanelOpen(id);
    });
  };
  const toggleOverview = (trigger: HTMLButtonElement) => togglePanel("overview", trigger);
  const switchTo = (name: string) => run(liveWorkspaces({ kind: "manage", action: { switch: name } }));

  const switchFromOverview = (name: string) => changePanel(async () => {
    await barPanelClose();
    await liveWorkspaces({ kind: "manage", action: { switch: name } });
  });

  const stops = (includeWidgets: boolean) => Array.from(bar.current?.querySelectorAll<HTMLButtonElement>(
    includeWidgets ? FOCUS_STOPS : "nav .bar-slot",
  ) ?? []);
  const leave = () => {
    setKeyboard(false);
    // The outline belongs to keyboard mode, so no slot keeps focus after it.
    if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
    if (!passing.current) void barRelease().catch(() => {});
  };
  const onKeyDown = (event: globalThis.KeyboardEvent) => {
    if (event.key === "Escape") {
      event.preventDefault();
      if (panel) closePanelToTrigger();
      else leave();
      return;
    }
    if (panel) return;
    const active = document.activeElement;
    const includeWidgets = event.key === "Tab" || Boolean(active?.matches(WIDGET_STOPS));
    const buttons = stops(includeWidgets);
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
    const out = paired && includeWidgets ? stepsOut(index, buttons.length, event.key, event.shiftKey) : null;
    if (out) {
      event.preventDefault();
      passing.current = true;
      void barFocusPass(out === "first").catch(() => false).then((passed) => {
        if (passed) {
          leave();
          return;
        }
        passing.current = false;
        // No other window took the keyboard, so focus wraps around here.
        if (next !== null) buttons[next]?.focus();
      });
      return;
    }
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
    if (!panel) openedByHover.current = false;
  }, [panel]);

  useEffect(() => {
    // Rust sees the pointer leave this window even when WebKit does not.
    const left = getCurrentWindow().listen(BAR_POINTER_LEFT_EVENT, () => leaveForHoverRef.current());
    return () => {
      cancelHoverRef.current();
      void left.then((unlisten) => unlisten()).catch(() => {});
    };
  }, []);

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
        setParked(false);
        setState((current) => !current || snapshot.revision > current.revision ? snapshot : current);
      }
    };
    // Subscribe first so a change during the initial read cannot be missed.
    const subscription = getCurrentWindow().listen<BarState>(BAR_STATE_EVENT, ({ payload }) => update(payload));
    const focus = getCurrentWindow().listen<BarFocusStart | null>(BAR_FOCUS_EVENT, ({ payload }) => {
      if (disposed) return;
      passing.current = false;
      setKeyboard(true);
      if (document.activeElement?.closest(".bar-panel")) return;
      const buttons = Array.from(bar.current?.querySelectorAll<HTMLButtonElement>(FOCUS_STOPS) ?? []);
      // Passed from a rail or its notch tab: start at the near end of this window's stops.
      const start = payload === "first" ? buttons[0]
        : payload === "last" ? buttons[buttons.length - 1]
        : buttons.find((button) => button.hasAttribute("aria-current")) ?? buttons[0];
      start?.focus();
    });
    // Rust has already released the keyboard, so only the page's own state resets.
    const resigned = getCurrentWindow().listen(BAR_RESIGNED_EVENT, () => {
      if (disposed) return;
      setKeyboard(false);
      if (document.activeElement instanceof HTMLElement && document.activeElement.matches(".bar-slot")) {
        document.activeElement.blur();
      }
    });
    const parking = getCurrentWindow().listen(BAR_PARKED_EVENT, () => { if (!disposed) setParked(true); });
    const folding = getCurrentWindow().listen<number>(BAR_WING_FOLD_EVENT, ({ payload }) => {
      if (!disposed) setFold(payload);
    });
    void Promise.all([subscription, folding, parking]).then(() => disposed ? undefined : barState().then(update)).catch(() => {});
    return () => {
      disposed = true;
      void subscription.then((unlisten) => unlisten()).catch(() => {});
      void focus.then((unlisten) => unlisten()).catch(() => {});
      void resigned.then((unlisten) => unlisten()).catch(() => {});
      void folding.then((unlisten) => unlisten()).catch(() => {});
      void parking.then((unlisten) => unlisten()).catch(() => {});
    };
  }, []);

  // `bar` is set once the first state renders, so these hooks wait for the layout.
  useGlass(bar, active.theme, active.sleeve, state && !parked ? `${state.display.layout}:${state.display.id}` : null);
  const currentName = state?.workspaces.rows.find((row) => row.showing && row.displayId === state.display.id)?.name ?? null;
  useMarkerGlide(bar, currentName, capsuleMotion, active.speed, active.sweep);

  if (!state || parked) return null;
  const { display, workspaces } = state;
  const rail = display.layout === "rail-left" || display.layout === "rail-right";
  const notched = !rail && display.notchHeight > 0 && display.notchWidth > 0;
  const preset = presetValues(display.preset);
  const { wsPlace } = preset;
  // Rails draw tabs as grouped columns, as the studio does.
  const group = rail && preset.group === "tabs" ? "grouped" : preset.group;
  // A rail's Workspaces live in their own notch-tab window, drawn like capsules.
  const notchTab = display.layout === "notch-tab";
  const capsuleLayout = display.layout === "capsules" || notchTab;
  // Rails keep the Workspaces at the notch; capsules can move them into the first left capsule.
  const workspacesLeft = display.layout === "capsules" && (wsPlace === "left" || (wsPlace === "auto" && !notched));
  // External gap splits the notch tab around a gap as if it had a camera.
  const split = (notched || (capsuleLayout && preset.extCam)) && !workspacesLeft;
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
  const [left, right] = splitSlots(buttons, split || centreWing);
  const look = presetStyle(display.preset);
  const geometry = {
    // Matches the window: the capsule row from the preset, or the camera if taller.
    "--bar-height": `${Math.max(capsuleLayout ? capsuleRow(preset, display.notchHeight > 0) : 32, display.notchHeight)}px`,
    "--notch-height": `${display.notchHeight}px`,
    // The notch extension matches the camera; a notch tab uses the preset's height.
    "--sleeve-height": `${notched ? display.notchHeight : preset.extH}px`,
    "--bar-camera-width": `${display.notchWidth}px`,
    "--bar-camera-offset": `${display.notchOffset}px`,
    // The capsules line up with the tiled windows' sides.
    ...(display.windowSides ? {
      "--cap-side-start": `${display.windowSides.left}px`,
      "--cap-side-end": `${display.windowSides.right}px`,
    } : {}),
    ...look.style,
  } as CSSProperties;
  const groups = widgetGroups(display.widgets);
  const widget = (id: string) => {
    if (id === "cpu" || id === "memory") {
      // On narrow displays Memory sits icon-only beside CPU.
      return (
        <SystemWidget key={id} kind={id}
          iconOnly={id === "memory" && display.narrow} expanded={panel?.id === id}
          onClick={(event) => togglePanel(id, event.currentTarget)} />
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
        expanded={panel?.id === id} onOpen={(trigger) => togglePanel(id, trigger)} />;
    }
    if (id === "frontApp") {
      return state.frontApp && <FrontAppWidget key={id} app={state.frontApp} iconOnly={display.narrow || rail} />;
    }
    if (id !== "workspaces") return null;
    return (
      <nav key={id} data-panel-owner aria-label="Workspaces"
        className={workspacesLeft ? "bar-cap bar-workspaces-capsule" : `bar-centre${split ? " bar-split" : ""}`}>
        <div className="bar-workspace-row">
          {workspaces.managing ? left : <span className="bar-status">{rail ? "Off" : "Window management is off"}</span>}
        </div>
        {split && <div className="bar-workspace-row">{workspaces.managing && right}</div>}
        {capsuleLayout && !workspacesLeft && preset.sweep && <span className="bar-sweep" aria-hidden="true"><i /></span>}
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
  // Capsules keep the cup's place before the battery, so it joins the Device capsule.
  const rightIds = cupBefore
    ? groups.right.flatMap((id) => id === cupBefore ? ["cup", id] : [id])
    : [...groups.right, "cup"];
  const capsules = (ids: string[], side: string) => capsuleGroups(ids, group).map((members, index) => (
    <div key={`${side}:${members.join(",")}`} className={`bar-cap${group === "tabs" ? " bar-tab" : ""}`}
      style={{ "--cap-index": index } as CSSProperties}>
      {members.map((id) => id === "cup" ? cup : widget(id))}
    </div>
  ));
  const problem = failure && (
    <span className="bar-error" role="alert" title={failure}><Icon name="warn" /> {rail ? "" : failure}</span>
  );
  const className = `workspace-bar bar-${display.layout}${notchTab ? " bar-capsules" : ""}${rail ? " bar-rail" : ""}${display.narrow ? " bar-narrow" : ""}`;

  const detail = panel && (panel.id !== "overview" || workspaces.managing) && (
    <PanelHost
      key={panel.session}
      panel={panel}
      displayId={display.id}
      layout={display.layout}
      trigger={panelTrigger}
      onSwitch={switchFromOverview}
    />
  );

  if (centreWing) {
    return (
      <main ref={bar} className={className} style={geometry} data-keyboard={keyboard || undefined} {...look.data}
        data-hover={hovering || undefined} onPointerMove={pointerMoved} onPointerLeave={pointerLeft}>
        <CentreWing
          leading={<div className="bar-leading">{groups.left.map(widget)}{problem}</div>}
          trailing={<div className="bar-trailing">{rightWidgets}</div>}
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
      <main ref={bar} className={className} style={geometry} data-keyboard={keyboard || undefined} {...look.data}
        data-hover={hovering || undefined} onPointerMove={pointerMoved} onPointerLeave={pointerLeft}>
        <div className="bar-rail-top" data-panel-owner>
          {capsules(groups.left, "left")}
        </div>
        <hr className="bar-divider" />
        {/* The Workspaces sit at the notch, in the rail's notch-tab window. */}
        <div className="bar-rail-middle">{groups.centre.filter((id) => id !== "workspaces").map(widget)}</div>
        <div className="bar-rail-bottom" data-panel-owner>
          {problem}
          {capsules(rightIds, "right")}
        </div>
        {detail}
      </main>
    );
  }
  if (notchTab) {
    return (
      <main ref={bar} className={className} style={geometry} data-keyboard={keyboard || undefined} {...look.data}
        data-hover={hovering || undefined} onPointerMove={pointerMoved} onPointerLeave={pointerLeft}>
        {groups.centre.filter((id) => id === "workspaces").map(widget)}
        {problem}
        {detail}
      </main>
    );
  }
  if (display.layout === "capsules") {
    return (
      <main ref={bar} className={className} style={geometry} data-keyboard={keyboard || undefined} {...look.data}
        data-hover={hovering || undefined} onPointerMove={pointerMoved} onPointerLeave={pointerLeft}>
        <div className="bar-leading" data-panel-owner>
          {workspacesLeft && groups.centre.map(widget)}
          {capsules(groups.left, "left")}
          {problem}
        </div>
        {!workspacesLeft && groups.centre.map(widget)}
        <div className="bar-trailing-track">
          <div className="bar-trailing" data-panel-owner>{capsules(rightIds, "right")}</div>
        </div>
        {detail}
      </main>
    );
  }
  return (
    <main ref={bar} className={className} style={geometry} data-keyboard={keyboard || undefined} {...look.data}
        data-hover={hovering || undefined} onPointerMove={pointerMoved} onPointerLeave={pointerLeft}>
      <div className="bar-leading" data-panel-owner>
        {groups.left.map(widget)}
        {problem}
      </div>
      {groups.centre.map(widget)}
      <div className="bar-trailing-track">
        <div className="bar-trailing" data-panel-owner>
          {rightWidgets}
        </div>
      </div>
      {detail}
    </main>
  );
}
