import { useState } from "react";
import { Segmented } from "../../app/controls";
import type { NamedWorkspace } from "../api";
import { DIGITS, bindingAt, describe, digitFor } from "../keyBindings";
import { plateStyle } from "../presentation";
import type { Selection } from "../selection";
import type { TilingSettings } from "../tiling";

type Mode = "switch" | "send";

export default function KeysStrip({ rows, tiling, onSelect, onCreate }: {
  rows: NamedWorkspace[];
  tiling: TilingSettings | null;
  onSelect: (selection: Selection) => void;
  onCreate?: (prefill: { digit: string }) => void;
}) {
  const [mode, setMode] = useState<Mode>("switch");
  const owners = new Map<string, { row: NamedWorkspace; index: number }>();
  rows.forEach((row, index) => {
    const digit = digitFor(tiling, row.name, mode);
    if (digit && !owners.has(digit)) owners.set(digit, { row, index });
  });
  const chord = (digit: string) => (mode === "switch" ? `Alt+${digit}` : `Alt+Shift+${digit}`);
  return (
    <section className="map-keys" aria-label="Workspace keys" onClick={(event) => event.stopPropagation()}>
      <header className="map-keys-head">
        <h3>Workspace keys</h3>
        <Segmented<Mode> label="What the keys do" size="sm" value={mode} onChange={setMode}
          options={[{ value: "switch", label: "Switch" }, { value: "send", label: "Send and follow" }]} />
      </header>
      <div className="map-keys-row">
        <span className="map-key-mod" aria-hidden="true">
          <kbd className="kc lg">{mode === "switch" ? "⌥" : "⌥⇧"}</kbd>
          <small>{mode === "switch" ? "Option" : "Option Shift"}</small>
        </span>
        <span className="map-key-plus" aria-hidden="true">+</span>
        {DIGITS.map((digit) => {
          const owner = owners.get(digit);
          const other = owner ? null : bindingAt(tiling, chord(digit));
          const caption = owner ? owner.row.name : other ? "In use" : "Free";
          const label = owner
            ? `${mode === "switch" ? "⌥" : "⌥⇧"}${digit}: ${mode === "switch" ? "switch to" : "send the window to"} ${owner.row.name}`
            : other ? `${mode === "switch" ? "⌥" : "⌥⇧"}${digit} ${describe(other)}` : `${mode === "switch" ? "⌥" : "⌥⇧"}${digit}: free`;
          return (
            <button key={digit} type="button" className={`map-key${owner ? " set" : other ? " other" : " free"}`} aria-label={label} title={label}
              onClick={(event) => {
                event.stopPropagation();
                if (owner) onSelect({ kind: "workspace", workspace: owner.row.name, index: owner.index });
                else if (!other && onCreate) onCreate({ digit });
                else onSelect({ kind: "setup", page: "keys" });
              }}>
              <span className="kc lg" style={owner ? { boxShadow: `inset 0 -3px 0 ${String(plateStyle(owner.row.color, owner.index).background)}` } : undefined}>{digit}</span>
              <small>{caption}</small>
            </button>
          );
        })}
      </div>
    </section>
  );
}
