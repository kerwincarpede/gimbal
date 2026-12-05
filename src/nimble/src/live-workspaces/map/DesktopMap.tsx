import { useEffect, useRef, useState, type CSSProperties, type MouseEvent, type ReactNode } from "react";
import type { Platform } from "../../runtime/types";
import type { ManagementStatus, NamedWorkspace } from "../api";
import { displayState, plateStyle } from "../presentation";
import { BAR_PART_NAMES, type BarPart, type Selection } from "../selection";
import type { TilingSettings } from "../tiling";
import KeysStrip from "./KeysStrip";
import { NotConnectedRow } from "./NotConnected";
import type { NotConnected } from "./remembered";
import { displayLayout, placeDisplays, sampleWindows } from "./layout";

export interface DesktopMapProps {
  status: ManagementStatus;
  rows: NamedWorkspace[];
  tiling: TilingSettings | null;
  platform: Platform;
  selection: Selection;
  barOn: boolean;
  paused: boolean;
  onSelect: (selection: Selection) => void;
  /** Moves a Workspace to another display when its chip is dropped on that display's shelf. */
  onMove?: (workspace: string, display: string) => void;
  /** Remembered displays that aren't connected now. */
  away?: NotConnected[];
  /** Opens New Workspace, from a shelf's + (with its display) or a free key. */
  onCreate?: (prefill: { display?: string; digit?: string }) => void;
  hiddenReadings?: Record<string, BarPart[]>;
}

const READINGS: BarPart[] = ["frontApp", "aiUsage", "cpu", "memory", "battery", "volume", "clock"];

/** What each reading shows on the map: a sample, like the windows. */
function readingText(part: BarPart, now: Date): string {
  switch (part) {
    case "frontApp": return "App";
    case "aiUsage": return "AI";
    case "cpu": return "CPU";
    case "memory": return "MEM";
    case "battery": return "100%";
    case "volume": return "VOL";
    case "clock": return `${String(now.getHours()).padStart(2, "0")}:${String(now.getMinutes()).padStart(2, "0")}`;
    default: return "";
  }
}
function same(a: Selection, b: Selection) {
  return JSON.stringify(a) === JSON.stringify(b);
}

function summary(displays: ManagementStatus["displays"]): string {
  if (!displays.length) return "";
  const main = displays.find((display) => display.primary) ?? displays[0];
  return `${displays.length} ${displays.length === 1 ? "display" : "displays"} · ${main.name} is main`;
}

export default function DesktopMap({ status, rows, tiling, platform, selection, barOn, paused, onSelect, onMove, away = [], onCreate, hiddenReadings = {} }: DesktopMapProps) {
  const stage = useRef<HTMLDivElement>(null);
  const dragging = useRef<string | null>(null);
  const [over, setOver] = useState<string | null>(null);
  const [room, setRoom] = useState(640);
  useEffect(() => {
    const element = stage.current;
    if (!element || typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(([entry]) => setRoom(Math.max(200, entry.contentRect.width - 32)));
    observer.observe(element);
    return () => observer.disconnect();
  }, []);
  const { placed, scale, scrolls } = placeDisplays(status.displays, room);
  const now = new Date();
  const macos = platform === "macos";
  const owners = rows.map((row, index) => ({ row, index, id: displayState(row, status) }));
  const focusedOn = status.workspaces?.find((workspace) => workspace.focused)?.displayId;
  const focusDisplay = placed.find(({ display }) => display.id === focusedOn) ?? placed.find(({ display }) => display.primary) ?? placed[0];
  const live = status.ownership === "manager" && !!status.enabled && !!status.workspaces?.some((workspace) => workspace.apps !== undefined);
  const part = (label: string, value: Selection, className: string, style?: CSSProperties, content?: ReactNode) => (
    <button key={label} type="button" className={`map-part ${className}`} style={style} aria-label={label} title={label}
      aria-pressed={same(selection, value)} onClick={(event) => { event.stopPropagation(); onSelect(value); }}>{content}</button>
  );
  return (
    <section className="ws-map" aria-label="Your desktop">
      <header className="ws-map-head">
        <h2 className="ws-map-title">Your desktop</h2>
        <span className="ws-muted">{summary(status.displays)}</span>
        {selection.kind !== "desktop" && <button type="button" className="btn ghost sm" onClick={() => onSelect({ kind: "desktop" })}>Clear selection</button>}
      </header>
      {!placed.length && <p className="ws-muted">No connected displays were reported.</p>}
      <div className="map-board" onClick={() => onSelect({ kind: "desktop" })}>
      <div ref={stage} className={`map-stage${scrolls ? " scrolls" : ""}`} data-scale={Math.round(scale * 100)}>
        <div className="map-canvas">
          {placed.map(({ display, rect, portrait, bar }) => {
            const shelf = owners.filter(({ id }) => (id.state?.displayId ?? status.displays.find((screen) => screen.name === id.label)?.id) === display.id);
            const showing = shelf.find(({ id }) => id.state?.focused) ?? shelf.find(({ id }) => id.state?.active);
            const apps = live ? showing?.id.state?.apps ?? (showing ? [] : undefined) : undefined;
            const { layout: displayDefault, gap } = displayLayout(tiling, display, status.displays);
            const layout = showing?.row.layout ?? displayDefault;
            const barHeight = macos ? Math.max(14, Math.round(rect.height * 0.07)) : 0;
            const area = { x: 0, y: 0, width: rect.width - 8, height: rect.height - 8 - barHeight };
            const windows = sampleWindows(area, layout, Math.max(5, gap * 0.5 * scale), portrait || !!display.builtIn, apps?.length);
            const more = apps ? apps.length - windows.length : 0;
            const focused = display === focusDisplay?.display;
            return (
              <div key={display.id} className={`map-display${portrait ? " portrait" : ""}`} style={{ width: Math.max(rect.width, 140), marginTop: rect.y }}>
                <div className="map-frame" style={{ width: rect.width, height: rect.height }}>
                {part(`${display.name}${display.primary ? ", main display" : ""}`, { kind: "display", display: display.id }, "map-bezel",
                  { width: rect.width, height: rect.height })}
                <div className="map-screen" style={{ width: rect.width - 8, height: rect.height - 8 }}>
                  {macos && (barOn ? (
                    <div className={`map-bar ${bar}`} style={{ height: barHeight }}>
                      {part(`Workspace bar on ${display.name}`, { kind: "bar", display: display.id }, "map-bar-body")}
                      {part(`Workspace numbers on ${display.name}`, { kind: "barPart", part: "numbers", display: display.id }, "map-numbers", undefined,
                        shelf.slice(0, 9).map(({ row, index, id }) => (
                          <i key={row.name} className={id.state?.focused || id.state?.active ? "on" : undefined}>{index + 1}</i>
                        )))}
                      {bar !== "numbers" && (bar === "compact" ? READINGS.filter((id) => id === "frontApp" || id === "clock") : READINGS).map((id) => {
                        const hidden = hiddenReadings[display.id]?.includes(id);
                        return part(`${BAR_PART_NAMES[id]} on ${display.name}${hidden ? ", hidden" : ""}`, { kind: "barPart", part: id, display: display.id },
                          `map-reading r-${id}${hidden ? " off" : ""}`, undefined, readingText(id, now));
                      })}
                    </div>
                  ) : part(`Workspace bar is off on ${display.name}. Select to turn it on.`, { kind: "bar", display: display.id }, "map-bar-off",
                    { height: barHeight }, bar === "full" ? "Workspace bar is off" : null))}
                  <div className="map-windows" style={{ height: area.height }}>
                    {part(`Layout on ${display.name}`, { kind: "layout", display: display.id }, "map-space")}
                    {apps && !apps.length && <span className="map-empty">{showing ? `No windows on ${showing.row.name}` : "No windows"}</span>}
                    {windows.map((window, index) => {
                      const highlight = focused && index === 0;
                      const style = { left: window.x, top: window.y, width: window.width, height: window.height };
                      const app = apps?.[index] || (apps ? "Window" : "");
                      const title = app ? <span className="map-window-app">{app}{index === windows.length - 1 && more > 0 ? ` +${more}` : ""}</span> : undefined;
                      return highlight
                        ? part("Focus highlight", { kind: "focus" }, `map-window focus${paused ? " paused" : ""}`, style, title)
                        : <span key={index} className="map-window-wrap">{part(app ? `${app} window on ${display.name}` : `Sample window on ${display.name}`, { kind: "layout", display: display.id }, "map-window", style, title)}</span>;
                    })}
                  </div>
                </div>
                </div>
                {display.builtIn ? <span className="map-base" style={{ width: rect.width + 24 }} aria-hidden="true" />
                  : <span className="map-stand" aria-hidden="true"><i /><b /></span>}
                <div className="map-name"><strong>{display.name}</strong>{display.primary && <span className="map-tag">Main</span>}{display.builtIn && <span className="map-tag">Built-in</span>}
                  <small>{display.workArea.width} × {display.workArea.height}</small></div>
                <ul className={`map-shelf${over === display.id ? " drop" : ""}`} aria-label={`Workspaces on ${display.name}`}
                  onDragOver={(event) => { if (dragging.current && onMove) { event.preventDefault(); setOver(display.id); } }}
                  onDragLeave={() => setOver(null)}
                  onDrop={(event) => {
                    event.preventDefault();
                    const name = dragging.current;
                    dragging.current = null;
                    setOver(null);
                    if (name && onMove && !shelf.some(({ row }) => row.name === name)) onMove(name, display.id);
                  }}>
                  {shelf.map(({ row, index }) => <li key={row.name} draggable={!!onMove}
                    onDragStart={(event) => { dragging.current = row.name; event.dataTransfer.effectAllowed = "move"; event.dataTransfer.setData("text/plain", row.name); }}
                    onDragEnd={() => { dragging.current = null; setOver(null); }}>
                    {part(`${row.name}, Workspace ${index + 1}`, { kind: "workspace", workspace: row.name, index }, "map-chip", undefined,
                      <><span className="ws-plate small" style={plateStyle(row.color, index)}>{index + 1}</span>{row.name}</>)}
                  </li>)}
                  {onCreate && <li><button type="button" className="map-part map-chip map-add" aria-label={`New Workspace on ${display.name}`} title={`New Workspace on ${display.name}`}
                    onClick={(event) => { event.stopPropagation(); onCreate({ display: display.id }); }}>+</button></li>}
                </ul>
              </div>
            );
          })}
        </div>
      </div>
      {onMove && placed.length > 1 && rows.length > 0 && <p className="map-hint">Drag a Workspace under another display to move it there.</p>}
      <NotConnectedRow displays={away} selection={selection} onSelect={onSelect} />
      {macos && <KeysStrip rows={rows} tiling={tiling} onSelect={onSelect} onCreate={onCreate} />}
      <MapShortcuts macos={macos} barOn={barOn} onSelect={onSelect} onCreate={onCreate} />
      </div>
    </section>
  );
}

function MapShortcuts({ macos, barOn, onSelect, onCreate }: {
  macos: boolean;
  barOn: boolean;
  onSelect: (selection: Selection) => void;
  onCreate?: (prefill: { display?: string; digit?: string }) => void;
}) {
  const go = (selection: Selection) => (event: MouseEvent) => { event.stopPropagation(); onSelect(selection); };
  return (
    <nav className="map-shortcuts" aria-label="Go to">
      {onCreate && <button type="button" className="btn sm" onClick={(event) => { event.stopPropagation(); onCreate({}); }}>New Workspace</button>}
      {macos && <button type="button" className="btn sm" onClick={go({ kind: "bar", display: null })}>{barOn ? "Workspace bar" : "Workspace bar · Off"}</button>}
      <button type="button" className="btn sm" onClick={go({ kind: "focus" })}>Focus highlight</button>
      <button type="button" className="btn sm" onClick={go({ kind: "setup", page: "layout" })}>Layout and spacing</button>
      <button type="button" className="btn sm" onClick={go({ kind: "setup", page: "keys" })}>Keys</button>
      <button type="button" className="btn sm" onClick={go({ kind: "setup", page: "rules" })}>App rules</button>
      <button type="button" className="btn sm" onClick={go({ kind: "setup", page: "events" })}>Events</button>
    </nav>
  );
}
