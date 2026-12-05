import { useId, useRef, useState } from "react";
import { Icon, type IconName } from "../../app/icons";
import { forget, remember, remembered } from "../../leader/storage";
import type { Selection } from "../selection";

const HEIGHT_KEY = "nimble.workspaces.actionsHeight";
const DEFAULT = 29;
const MIN = 15;
const MAX = 55;
const clamp = (value: number) => Math.max(MIN, Math.min(MAX, Math.round(value)));

interface Card {
  icon: IconName;
  title: string;
  hint: string;
  run: () => void;
}

interface Props {
  selection: Selection;
  display?: { name: string; id: string };
  macos: boolean;
  barOn: boolean;
  onSelect: (value: Selection) => void;
  onCreate?: (prefill: { display?: string }) => void;
}

export default function MapActions({ selection, display, macos, barOn, onSelect, onCreate }: Props) {
  const id = useId();
  const drag = useRef<{ y: number; start: number; height: number; pointer: number } | null>(null);
  const [height, setHeight] = useState(() => {
    const stored = Number(remembered(HEIGHT_KEY) ?? DEFAULT);
    return Number.isFinite(stored) ? clamp(stored) : DEFAULT;
  });
  const resize = (value: number) => {
    setHeight(clamp(value));
    remember(HEIGHT_KEY, String(clamp(value)));
  };
  const reset = () => { setHeight(DEFAULT); forget(HEIGHT_KEY); };
  const scope = display?.id ?? null;
  const setup = (page: "layout" | "keys" | "rules" | "events") => () => onSelect({ kind: "setup", page });
  const cards: Record<string, Card> = {
    create: { icon: "plus", title: "New Workspace", hint: display ? `Group windows on ${display.name}.` : "Give a group of windows its own space.", run: () => onCreate?.(display ? { display: display.id } : {}) },
    bar: { icon: "menu", title: barOn ? "Workspace bar" : "Workspace bar · Off", hint: display ? `Choose what shows on ${display.name}.` : "Choose what shows above your windows.", run: () => onSelect({ kind: "bar", display: scope }) },
    numbers: { icon: "bench", title: "Workspace numbers", hint: "Choose how the current Workspace stands out.", run: () => onSelect({ kind: "barPart", part: "numbers", display: scope }) },
    focus: { icon: "capture", title: "Focus highlight", hint: "Mark the window you’re typing in.", run: () => onSelect({ kind: "focus" }) },
    layout: { icon: "tiles", title: "Layout and spacing", hint: display ? `Arrange windows on ${display.name}.` : "Set how windows share the screen.", run: display ? () => onSelect({ kind: "layout", display: display.id }) : setup("layout") },
    keys: { icon: "key", title: "Keys", hint: "Switch Workspaces or send a window with a shortcut.", run: setup("keys") },
    rules: { icon: "exclude", title: "App rules", hint: "Keep an app floating or out of tiling.", run: setup("rules") },
    events: { icon: "play", title: "Events", hint: "Run a command when focus or Workspace changes.", run: setup("events") },
  };
  const choices = {
    desktop: ["create", "focus", "bar", "layout", "keys", "rules", "events"],
    guide: ["create", "keys", "focus"],
    workspace: ["keys", "focus", "rules", "events"],
    display: ["layout", "create", "bar", "focus"],
    layout: ["focus", "rules", "create"],
    focus: ["layout", "bar", "rules"],
    bar: ["numbers", "focus", "keys"],
    barPart: ["bar", "focus", "keys"],
    setup: ["create", "focus", "layout", "keys"],
  }[selection.kind].filter((key) => (key !== "create" || onCreate) && (key !== "bar" && key !== "numbers" || macos)
    && !(selection.kind === "setup" && selection.page === key));
  return <>
    <div className="map-action-split" role="separator" tabIndex={0} aria-label="Resize action panel" aria-controls={id}
      aria-orientation="horizontal" aria-valuemin={MIN} aria-valuemax={MAX} aria-valuenow={height} aria-valuetext={`${height}% of the map`}
      title="Drag to resize · double-click to reset" onDoubleClick={reset}
      onPointerDown={(event) => {
        const room = event.currentTarget.parentElement?.clientHeight;
        if (event.button !== 0 || !room) return;
        event.preventDefault();
        event.currentTarget.focus();
        event.currentTarget.setPointerCapture(event.pointerId);
        drag.current = { y: event.clientY, start: height, height: room, pointer: event.pointerId };
      }} onPointerMove={(event) => {
        const d = drag.current;
        if (d && d.pointer === event.pointerId) resize(d.start + 100 * (d.y - event.clientY) / d.height);
      }} onLostPointerCapture={() => { drag.current = null; }} onKeyDown={(event) => {
        const step = event.shiftKey ? 10 : 2;
        switch (event.key) {
          case "ArrowUp": resize(height + step); break;
          case "ArrowDown": resize(height - step); break;
          case "Home": resize(MIN); break;
          case "End": resize(MAX); break;
          default: return;
        }
        event.preventDefault();
      }} />
    <nav className="map-actions" id={id} aria-label="Next actions" style={{ flexBasis: `${height}%` }}>
      <h3>Next actions{selection.kind === "workspace" ? <small>{selection.workspace}</small> : display && <small>{display.name}</small>}</h3>
      <div className="map-action-cards">{choices.map((key) => {
        const { icon, title, hint, run } = cards[key];
        return <button key={key} type="button" aria-label={title} aria-describedby={`${id}-${key}`} onClick={run}>
          <Icon name={icon} /><strong>{title}</strong><small id={`${id}-${key}`}>{hint}</small>
        </button>;
      })}</div>
    </nav>
  </>;
}
