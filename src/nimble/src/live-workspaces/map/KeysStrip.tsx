import type { NamedWorkspace } from "../api";
import { chordsFor } from "../keyBindings";
import { plateStyle } from "../presentation";
import type { Selection } from "../selection";
import type { TilingSettings } from "../tiling";

const DIGITS = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"];

/** The digit a Workspace's switch key ends with, if any. */
export function switchDigit(tiling: TilingSettings | null, workspace: string): string | null {
  for (const chord of chordsFor(tiling, { kind: "switch", workspace })) {
    const key = chord.split("+").pop()?.trim() ?? "";
    if (/^\d$/.test(key)) return key;
  }
  return null;
}

/** The Workspace keys keyboard under the map: one keycap per digit, with its Workspace's plate. */
export default function KeysStrip({ rows, tiling, onSelect, onCreate }: {
  rows: NamedWorkspace[];
  tiling: TilingSettings | null;
  onSelect: (selection: Selection) => void;
  /** Opens New Workspace with a free digit filled in. */
  onCreate?: (prefill: { digit: string }) => void;
}) {
  const owners = new Map<string, { row: NamedWorkspace; index: number }>();
  rows.forEach((row, index) => {
    const digit = switchDigit(tiling, row.name);
    if (digit && !owners.has(digit)) owners.set(digit, { row, index });
  });
  return (
    <div className="map-keys" role="group" aria-label="Workspace keys">
      {DIGITS.map((digit) => {
        const owner = owners.get(digit);
        const label = owner ? `${digit}: ${owner.row.name}` : `${digit}: free`;
        return (
          <button key={digit} type="button" className={`kc map-key${owner ? " set" : ""}`} aria-label={label} title={label}
            onClick={() => {
              if (owner) onSelect({ kind: "workspace", workspace: owner.row.name, index: owner.index });
              else if (onCreate && digit !== "0") onCreate({ digit });
              else onSelect({ kind: "setup", page: "keys" });
            }}>
            <span>{digit}</span>
            {owner && <span className="ws-plate small" style={plateStyle(owner.row.color, owner.index)} aria-hidden="true">{owner.index + 1}</span>}
          </button>
        );
      })}
    </div>
  );
}
