import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import { Segmented } from "../app/controls";
import { Icon } from "../app/icons";
import { keyLabel } from "../app/keys";
import { useHost } from "../app/platform";
import { recordedKey } from "../leader/triggers";
import { liveWorkspaces } from "./api";
import type { Platform } from "../runtime/types";
import {
  applyPlan, assess, bind, chordId, chordsFor, clearAll, digitsOutOfOrder, refusedChords, renumber, shortChord,
  setWrap, suggestions, unbind, wrapState, type KeyCell, type Planned,
} from "./keyBindings";
import { plateStyle } from "./presentation";
import type { SetupProps } from "./SetupControls";
import type { TilingSettings } from "./tiling";

function cellId(cell: KeyCell): string {
  return "workspace" in cell ? `${cell.kind}:${cell.workspace}` : cell.kind;
}

function cellName(cell: KeyCell): string {
  switch (cell.kind) {
    case "switch": return `Switch to ${cell.workspace}`;
    case "send": return `Send window to ${cell.workspace} and follow`;
    case "previous": return "Previous Workspace";
    case "next": return "Next Workspace";
    case "back": return "Back to the last Workspace";
  }
}

const HELD = [["ctrlKey", "Control"], ["altKey", "Alt"], ["shiftKey", "Shift"], ["metaKey", "Super"]] as const;

/** A key cell: shows its chord, and records a new one when chosen. */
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
  const record = (event: KeyboardEvent) => {
    if (!recording) {
      if ((event.key === "Backspace" || event.key === "Delete") && chords.length) {
        event.preventDefault();
        onClear();
      }
      return;
    }
    // While recording, every key is the cell's, Tab and Esc included.
    event.preventDefault();
    event.stopPropagation();
    if (event.repeat) return;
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
  const label = chords.length ? keyLabel(chords[0], platform) : "No key";
  return (
    <span className="ws-chord">
      <button type="button" disabled={disabled}
        className={`kc sm${recording ? " listening" : ""}${chords.length ? "" : " empty"}${refused ? " bad" : ""}`}
        aria-label={recording ? `${cellName(cell)}: listening. Press keys, Esc cancels, Backspace clears.` : `${cellName(cell)}: ${label}. Press to record a new key.`}
        onClick={() => { setHeld(""); if (recording) onStop(); else onStart(); }} onKeyDown={record} onBlur={() => recording && onStop()}>
        {recording ? held || "…" : chords.length ? label : "—"}
      </button>
      {chords.length > 1 && <small className="ws-muted">also {chords.slice(1).map((chord) => keyLabel(chord, platform)).join(", ")}</small>}
      {refused && <small className="ws-warn"><Icon name="warn" /> Another app holds this key</small>}
    </span>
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
    const chords = chordsFor(tiling, cell);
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
      onClear: () => void apply((current) => unbind(current, cell), id),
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
  const lastName = names[names.length - 1];
  const nextKey = chordsFor(tiling, { kind: "next" })[0];

  return (
    <>
      <header>
        <h2>Keys</h2>
        {saveStatus}
      </header>
      <p className="ws-muted">{mac ? "These work anywhere while Nimble manages windows." : "Saved here and used on your Mac, where Nimble manages windows."}{" "}
        Window keys such as focus and move stay in tiling.toml, untouched.</p>
      <div className="ws-actions ws-wrap">
        <button type="button" className="btn" disabled={disabled} onClick={() => { setClearing(false); setSkipped([]); setPlan(suggestions(tiling, names, snapshot.leaderKeys, platform)); }}>Use the suggested keys</button>
        {digitsOutOfOrder(tiling, names) && <button type="button" className="btn" disabled={disabled} onClick={() => {
          setSkipped(renumber(tiling, names).skipped);
          void apply((current) => renumber(current, names).settings);
        }}>Match digit keys to the order</button>}
        <button type="button" className="btn ghost" disabled={disabled || !bound} onClick={() => { setPlan(null); setClearing(true); }}>Clear all</button>
      </div>
      {snapshot.status.shortcutError && <p className="ws-clash" role="alert"><Icon name="warn" /> {snapshot.status.shortcutError}</p>}
      {plan && <section className="ws-card" aria-label="Suggested keys">
        <header className="ws-card-head">
          <h3>Suggested keys</h3>
          <div className="ws-actions">
            {plan.some((step) => !step.skipped) && <button type="button" className="btn ink" disabled={disabled} onClick={() => { void apply((current) => applyPlan(current, plan, stop)); setPlan(null); }}>Add keys</button>}
            <button type="button" className="btn ghost" onClick={() => setPlan(null)}>Cancel</button>
          </div>
        </header>
        {plan.some((step) => !step.skipped) ? <p>Add {plan.filter((step) => !step.skipped).length} keys to empty cells:</p> : <p>There’s nothing to add: every suggested key is set or taken.</p>}
        <ul className="ws-links">
          {plan.map((step) => <li key={cellId(step.cell)}>{cellName(step.cell)} · <kbd className="kc xs">{keyLabel(step.chord, platform)}</kbd>{step.skipped && <> · Skipped. {step.skipped}</>}</li>)}
        </ul>
      </section>}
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
    </>
  );
}

