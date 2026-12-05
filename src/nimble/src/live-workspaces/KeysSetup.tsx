import { useEffect, useRef, useState } from "react";
import Dialog from "../app/Dialog";
import { Segmented } from "../app/controls";
import { Icon } from "../app/icons";
import { keyLabel } from "../app/keys";
import { useHost } from "../app/platform";
import { recordedKey } from "../leader/triggers";
import { liveWorkspaces } from "./api";
import type { Platform } from "../runtime/types";
import {
  applyPlan, assess, bind, chordId, chordsFor, clearAll, DEFAULT_TOGGLE_NIMBLE, defaultToggleActive, digitsOutOfOrder, refusedChords, renumber, shortChord,
  setWrap, suggestions, unbind, windowCells, wrapState, type KeyCell, type Planned, type WindowCommand,
} from "./keyBindings";
import { plateStyle } from "./presentation";
import type { SetupProps } from "./SetupControls";
import type { TilingSettings } from "./tiling";

function cellId(cell: KeyCell): string {
  if (cell.kind === "window") return `window:${cell.command}`;
  return "workspace" in cell ? `${cell.kind}:${cell.workspace}` : cell.kind;
}

const WINDOW_NAMES: Record<WindowCommand, string> = {
  "focus left": "Focus left", "focus down": "Focus down", "focus up": "Focus up", "focus right": "Focus right",
  "move left": "Move left", "move down": "Move down", "move up": "Move up", "move right": "Move right",
  "join left": "Join left", "join down": "Join down", "join up": "Join up", "join right": "Join right",
  previous: "Previous window", next: "Next window", "resize shrink": "Shrink", "resize grow": "Grow",
  balance: "Even out sizes", "toggle-layout": "Tiles or Accordion", "toggle-float": "Float or tile",
  "toggle-fullscreen": "Fill the display", flatten: "Flatten the layout", "close-others": "Close other windows",
  "bar-focus": "Focus the Workspace bar", "toggle-display-awake": "Keep the display awake",
  "toggle-nimble": "Show or hide Nimble",
};

/** What each single window key does, under its name. */
const WINDOW_HINTS: Partial<Record<WindowCommand, string>> = {
  previous: "In layout order", next: "In layout order", "resize shrink": "By 50 points", "resize grow": "By 50 points",
  "toggle-layout": "For the focused window’s group", "toggle-float": "Takes it out of the layout, or puts it back",
  "toggle-fullscreen": "Inside the edge gaps; press again to go back", flatten: "Puts every window back in one row",
  "bar-focus": "Arrows move, Return switches, Esc leaves",
  "toggle-display-awake": "Press again to let the display sleep",
  "toggle-nimble": "Built in on macOS, and works with management off",
};

const DIRECTIONS = ["left", "down", "up", "right"] as const;
const DIRECTION_NAMES = { left: "Left", down: "Down", up: "Up", right: "Right" } as const;
const GRID_VERBS = [["focus", "Focus", "Move focus to the neighbouring window"], ["move", "Move", "Swap the window with its neighbour"], ["join", "Join", "Group the window with its neighbour"]] as const;
const SINGLE_COMMANDS: WindowCommand[] = ["previous", "next", "resize shrink", "resize grow", "balance", "toggle-layout", "toggle-float", "toggle-fullscreen", "flatten", "close-others", "bar-focus", "toggle-display-awake", "toggle-nimble"];

function cellName(cell: KeyCell): string {
  switch (cell.kind) {
    case "window": return WINDOW_NAMES[cell.command];
    case "switch": return `Switch to ${cell.workspace}`;
    case "send": return `Send window to ${cell.workspace} and follow`;
    case "previous": return "Previous Workspace";
    case "next": return "Next Workspace";
    case "back": return "Back to the last Workspace";
  }
}

const HELD = [["ctrlKey", "Control"], ["altKey", "Alt"], ["shiftKey", "Shift"], ["metaKey", "Super"]] as const;

/**
 * A key cell: shows its chord, and records a new one when chosen. While it
 * listens it takes every key from the window, so recording works even where
 * a click doesn't focus the button, as in WebKit on macOS.
 */
function ChordButton({ cell, chords, platform, recording, refused, disabled, onStart, onStop, onKeep, onRecord, onClear }: {
  cell: KeyCell;
  chords: string[];
  platform: Platform;
  recording: boolean;
  /** The system refused to register this cell's chord. */
  refused: boolean;
  disabled: boolean;
  onStart: () => void;
  onStop: () => void;
  /** A key went down without finishing a chord: keep listening. */
  onKeep: () => void;
  onRecord: (chord: string) => void;
  onClear: () => void;
}) {
  const [held, setHeld] = useState("");
  const button = useRef<HTMLButtonElement>(null);
  const handlers = useRef({ onStop, onKeep, onRecord, onClear });
  useEffect(() => {
    handlers.current = { onStop, onKeep, onRecord, onClear };
  });
  useEffect(() => {
    if (!recording) return;
    const listen = (event: KeyboardEvent) => {
      // While recording, every key is the cell's, Tab and Esc included.
      event.preventDefault();
      event.stopPropagation();
      if (event.repeat) return;
      const { onStop, onKeep, onRecord, onClear } = handlers.current;
      if (event.key === "Escape") return onStop();
      const modifiers = HELD.filter(([flag]) => event[flag]).map(([, name]) => name);
      if ((event.key === "Backspace" || event.key === "Delete") && !modifiers.length) {
        onClear();
        return onStop();
      }
      const chord = recordedKey(event, "shortcut");
      if (!chord) {
        setHeld(modifiers.length ? keyLabel(`${modifiers.join("+")}+…`, platform) : "");
        onKeep();
        return;
      }
      onRecord(shortChord(chord));
    };
    // A click anywhere else stops listening.
    const away = (event: PointerEvent) => {
      if (!button.current?.contains(event.target as Node)) handlers.current.onStop();
    };
    window.addEventListener("keydown", listen, true);
    window.addEventListener("pointerdown", away, true);
    return () => {
      window.removeEventListener("keydown", listen, true);
      window.removeEventListener("pointerdown", away, true);
    };
  }, [recording, platform]);
  const label = chords.length ? keyLabel(chords[0], platform) : "No key";
  return (
    <span className="ws-chord">
      <button ref={button} type="button" disabled={disabled}
        className={`kc sm${recording ? " listening" : ""}${chords.length ? "" : " empty"}${refused ? " bad" : ""}`}
        aria-label={recording ? `${cellName(cell)}: listening. Press keys, Esc cancels, Backspace clears.` : `${cellName(cell)}: ${label}. Press to record a new key.`}
        onClick={(event) => {
          setHeld("");
          event.currentTarget.focus();
          if (recording) onStop();
          else onStart();
        }}
        onKeyDown={(event) => {
          if (!recording && (event.key === "Backspace" || event.key === "Delete") && chords.length) {
            event.preventDefault();
            onClear();
          }
        }}>
        {recording ? held || "Press keys…" : chords.length ? label : "—"}
      </button>
      {chords.length > 1 && <small className="ws-muted">also {chords.slice(1).map((chord) => keyLabel(chord, platform)).join(", ")}</small>}
      {refused && <small className="ws-warn"><Icon name="warn" /> Another app holds this key</small>}
    </span>
  );
}

/** One group of suggestions in the dialog: what each key does and its key, or why it was skipped. */
function PlanTable({ title, plan, platform }: { title: string; plan: Planned[]; platform: Platform }) {
  if (!plan.length) return null;
  return (
    <section className="ws-plan" aria-label={title}>
      <h3>{title}</h3>
      <table>
        <tbody>{plan.map((step) => (
          <tr key={cellId(step.cell)} className={step.skipped ? "skipped" : undefined}>
            <th scope="row">{cellName(step.cell)}</th>
            <td><kbd className="kc xs">{keyLabel(step.chord, platform)}</kbd></td>
            <td>{step.skipped && <small className="ws-muted">Skipped. {step.skipped}</small>}</td>
          </tr>
        ))}</tbody>
      </table>
    </section>
  );
}

/** How long the recorder listens without a key, just under the manager's 15 seconds. */
const RECORD_FOR_MS = 14_000;

/** Switch and send-and-follow keys for each Workspace, and stepping between them. */
export default function KeysSetup({ snapshot, disabled, save, saveStatus }: SetupProps) {
  const { platform } = useHost();
  const tiling = snapshot.tiling;
  const names = snapshot.workspaces.map((row) => row.name);
  const [recording, setRecording] = useState<string | null>(null);
  const [notice, setNotice] = useState<{ cell: string; text: string } | null>(null);
  const [clash, setClash] = useState<{ cell: KeyCell; chord: string; does: string } | null>(null);
  const [plan, setPlan] = useState<Planned[] | null>(null);
  const [clearing, setClearing] = useState(false);
  const [skipped, setSkipped] = useState<Planned[]>([]);
  const wrap = wrapState(tiling);
  const [stopPreference, setStopPreference] = useState(true);
  const stop = wrap === null || wrap === "mixed" ? stopPreference : wrap === "stop";
  const wrapDisabled = wrap === null ? "Set a Previous or Next key first."
    : disabled ? "Fix tiling.toml first." : undefined;
  const refused = refusedChords(snapshot.status.shortcutError);
  const mac = platform === "macos";

  // Nimble's keys let go while recording, so pressing one records it. The
  // manager takes them back after 15 seconds (`RECORD_KEYS_FOR`), so the
  // recorder stops a little sooner unless keys keep coming.
  const [armed, setArmed] = useState(0);
  const holding = useRef(false);
  const holdKeys = (recording: boolean) => {
    holding.current = recording;
    void liveWorkspaces({ kind: "recordKeys", recording }).catch(() => {});
  };
  useEffect(() => {
    if (!recording) return;
    const timer = window.setTimeout(() => {
      setRecording(null);
      setNotice({ cell: recording, text: "Stopped listening. Choose the key again to record one." });
      holding.current = false;
      void liveWorkspaces({ kind: "recordKeys", recording: false }).catch(() => {});
    }, RECORD_FOR_MS);
    return () => window.clearTimeout(timer);
  }, [recording, armed]);
  useEffect(() => () => {
    if (holding.current) void liveWorkspaces({ kind: "recordKeys", recording: false }).catch(() => {});
  }, []);

  const apply = async (update: (current: TilingSettings) => TilingSettings, cell?: string) => {
    if (await save(update) && cell) setNotice(null);
  };
  const record = (cell: KeyCell, chord: string) => {
    setRecording(null);
    holdKeys(false);
    const verdict = assess(tiling, cell, chord, snapshot.leaderKeys, platform);
    if (verdict.kind === "refused") return setNotice({ cell: cellId(cell), text: verdict.message });
    if (verdict.kind === "same") return;
    if (verdict.kind === "clash") return setClash({ cell, chord: verdict.chord, does: verdict.does });
    setClash(null);
    void apply((current) => bind(current, cell, chord, stop), cellId(cell));
  };
  const cellProps = (cell: KeyCell) => {
    const id = cellId(cell);
    const saved = chordsFor(tiling, cell);
    const builtIn = cell.kind === "window" && cell.command === "toggle-nimble" && defaultToggleActive(tiling, platform);
    const chords = builtIn ? [DEFAULT_TOGGLE_NIMBLE] : saved;
    return {
      cell, chords, platform, disabled,
      recording: recording === id,
      refused: chords.some((chord) => refused.includes(chordId(chord))),
      onStart: () => {
        setNotice(null);
        setClash(null);
        setRecording(id);
        holdKeys(true);
      },
      onStop: () => {
        setRecording((current) => (current === id ? null : current));
        holdKeys(false);
      },
      onKeep: () => {
        setArmed((count) => count + 1);
        holdKeys(true);
      },
      onRecord: (chord: string) => record(cell, chord),
      // The built-in key has nothing saved to clear.
      onClear: () => { if (saved.length) void apply((current) => unbind(current, cell), id); },
    };
  };
  const inline = (cell: KeyCell) => {
    const id = cellId(cell);
    if (clash && cellId(clash.cell) === id) {
      const old = chordsFor(tiling, cell)[0];
      return (
        <div className="ws-clash" role="alert">
          <p>{keyLabel(clash.chord, platform)} already {clash.does}.</p>
          <button type="button" className="btn" disabled={disabled} onClick={() => { setClash(null); void apply((current) => bind(current, cell, clash.chord, stop), id); }}>Use it here</button>
          <button type="button" className="btn ghost" onClick={() => setClash(null)}>{old ? `Keep ${keyLabel(old, platform)}` : "Cancel"}</button>
        </div>
      );
    }
    if (notice?.cell === id) return <p className="ws-clash" role="alert"><Icon name="lock" /> {notice.text}</p>;
    return null;
  };
  const bound = names.reduce((count, name) => count + chordsFor(tiling, { kind: "switch", workspace: name }).length + chordsFor(tiling, { kind: "send", workspace: name }).length, 0)
    + (["previous", "next", "back"] as const).reduce((count, kind) => count + chordsFor(tiling, { kind }).length, 0);
  const windowBound = windowCells().reduce((count, cell) => count + chordsFor(tiling, cell).length, 0);
  const suggest = () => {
    setClearing(false);
    setSkipped([]);
    setPlan([
      ...suggestions(tiling, names, snapshot.leaderKeys, platform),
      ...suggestions(tiling, names, snapshot.leaderKeys, platform, "window"),
    ]);
  };
  const adding = plan?.filter((step) => !step.skipped).length ?? 0;
  const windowCell = (command: WindowCommand): KeyCell => ({ kind: "window", command });
  const lastName = names[names.length - 1];
  const nextKey = chordsFor(tiling, { kind: "next" })[0];

  return (
    <>
      <header>
        <h2>Keys</h2>
        {saveStatus}
      </header>
      <p className="ws-muted">{mac ? "These work anywhere while Nimble manages windows." : "Saved here and used on your Mac, where Nimble manages windows."}{" "}
        Choose a key, then press the keys you want. Esc cancels; Backspace clears.</p>
      <div className="ws-actions ws-wrap">
        <button type="button" className="btn" disabled={disabled} onClick={suggest}>Use the suggested keys…</button>
        {digitsOutOfOrder(tiling, names) && <button type="button" className="btn" disabled={disabled} onClick={() => {
          setSkipped(renumber(tiling, names).skipped);
          void apply((current) => renumber(current, names).settings);
        }}>Match digit keys to the order</button>}
        <button type="button" className="btn ghost" disabled={disabled || !bound} onClick={() => { setPlan(null); setClearing(true); }}>Clear Workspace keys</button>
      </div>
      {snapshot.status.shortcutError && <p className="ws-clash" role="alert"><Icon name="warn" /> {snapshot.status.shortcutError}</p>}
      {plan && <Dialog title="Suggested keys" className="ws-plan-dialog" onClose={() => setPlan(null)}
        footer={<>
          <button type="button" className="btn ghost" onClick={() => setPlan(null)}>Cancel</button>
          {adding > 0 && <button type="button" className="btn ink" disabled={disabled} data-autofocus
            onClick={() => { void apply((current) => applyPlan(current, plan, stop)); setPlan(null); }}>Add {adding} {adding === 1 ? "key" : "keys"}</button>}
        </>}>
        <div className="dlg-body">
          <p>{adding > 0 ? "Fills the keys you haven’t set. Keys you’ve set stay as they are." : "There’s nothing to add: every suggested key is set or taken."}</p>
          <PlanTable title="Workspaces" platform={platform} plan={plan.filter((step) => step.cell.kind !== "window")} />
          <PlanTable title="Windows" platform={platform} plan={plan.filter((step) => step.cell.kind === "window")} />
        </div>
      </Dialog>}
      {clearing && <section className="ws-card" role="alert">
        <p>Remove all {bound} Workspace keys? Window keys stay.</p>
        <div className="ws-actions">
          <button type="button" className="btn danger" disabled={disabled} onClick={() => { setClearing(false); void apply((current) => clearAll(current, names)); }}>Clear all keys</button>
          <button type="button" className="btn ghost" onClick={() => setClearing(false)}>Cancel</button>
        </div>
      </section>}
      {skipped.length > 0 && <section className="ws-card" role="status">
        <p>Some digit keys stayed as they were:</p>
        <ul className="ws-links">{skipped.map((step) => <li key={`${cellId(step.cell)} ${step.chord}`}>{cellName(step.cell)} · {keyLabel(step.chord, platform)} · {step.skipped}</li>)}</ul>
      </section>}
      <div className="ws-card ws-key-table">
        {names.length ? <table>
          <thead><tr><th scope="col">Workspace</th><th scope="col">Switch to it</th><th scope="col">Send window and follow</th></tr></thead>
          <tbody>{snapshot.workspaces.map((row, index) => {
            const switchCell: KeyCell = { kind: "switch", workspace: row.name };
            const sendCell: KeyCell = { kind: "send", workspace: row.name };
            return (
              <tr key={row.name}>
                <th scope="row"><span className="ws-plate small" style={plateStyle(row.color, index)}>{index + 1}</span> {row.name}</th>
                <td><ChordButton {...cellProps(switchCell)} />{inline(switchCell)}</td>
                <td><ChordButton {...cellProps(sendCell)} />{inline(sendCell)}</td>
              </tr>
            );
          })}</tbody>
        </table> : <p className="ws-muted">Add a Workspace to give it keys.</p>}
      </div>
      <section className="ws-card" aria-labelledby="ws-step-title">
        <h3 id="ws-step-title">Step through Workspaces</h3>
        <p className="ws-muted">In list order, on the focused display</p>
        <div className="ws-step-keys">
          {(["previous", "next", "back"] as const).map((kind) => (
            <div key={kind} className="ws-step">
              <span>{kind === "previous" ? "Previous" : kind === "next" ? "Next" : "Back"}</span>
              <ChordButton {...cellProps({ kind })} />
              {kind === "back" && <small className="ws-muted">Last Workspace you were on</small>}
              {inline({ kind })}
            </div>
          ))}
        </div>
        <div className="ws-field">
          <span>At the ends</span>
          <Segmented<"stop" | "wrap"> label="At the ends" size="sm" value={stop ? "stop" : "wrap"}
            onChange={(value) => {
              setStopPreference(value === "stop");
              void apply((current) => setWrap(current, value === "stop"));
            }}
            options={[
              { value: "stop", label: "Stop", disabled: wrapDisabled },
              { value: "wrap", label: "Wrap around", disabled: wrapDisabled },
            ]} />
          {wrap === "mixed" && <small className="ws-warn"><Icon name="warn" /> Previous and next keys differ. Choose one for both.</small>}
          <small className="ws-muted">
            {wrap === null ? wrapDisabled : stop
              ? `Stop · ${nextKey ? keyLabel(nextKey, platform) : "Next"} on ${lastName ?? "the last Workspace"} does nothing`
              : `Wrap around · ${nextKey ? keyLabel(nextKey, platform) : "Next"} on ${lastName ?? "the last Workspace"} goes to ${names[0] ?? "the first"}`}
          </small>
          <small className="ws-muted">Leader Cuts keep their own setting.</small>
        </div>
      </section>
      <section className="ws-card" aria-labelledby="ws-window-keys-title">
        <h3 id="ws-window-keys-title">Windows</h3>
        <p className="ws-muted">Keys for windows, the Workspace bar and the display.{windowBound ? "" : " None set yet."}</p>
        <div className="ws-key-table ws-direction-table">
          <table>
            <thead><tr><th scope="col"><span className="ws-hidden">Action</span></th>{DIRECTIONS.map((direction) => <th key={direction} scope="col">{DIRECTION_NAMES[direction]}</th>)}</tr></thead>
            <tbody>{GRID_VERBS.map(([verb, name, hint]) => (
              <tr key={verb}>
                <th scope="row">{name}<small className="ws-muted">{hint}</small></th>
                {DIRECTIONS.map((direction) => {
                  const cell = windowCell(`${verb} ${direction}`);
                  return <td key={direction}><ChordButton {...cellProps(cell)} />{inline(cell)}</td>;
                })}
              </tr>
            ))}</tbody>
          </table>
        </div>
        <div className="ws-step-keys ws-window-keys">
          {SINGLE_COMMANDS.map((command) => {
            const cell = windowCell(command);
            return (
              <div key={command} className="ws-step">
                <span>{WINDOW_NAMES[command]}</span>
                <ChordButton {...cellProps(cell)} />
                {WINDOW_HINTS[command] && <small className="ws-muted">{WINDOW_HINTS[command]}</small>}
                {inline(cell)}
              </div>
            );
          })}
        </div>
      </section>
    </>
  );
}

