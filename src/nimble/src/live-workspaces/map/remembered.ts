import { remember, remembered } from "../../leader/storage";
import type { ManagementStatus, NamedWorkspace } from "../api";
import { matchDisplay, type Displays } from "../presentation";
import type { TilingSettings } from "../tiling";

const KEY = "nimble.workspaces.knownDisplays";

export interface KnownDisplay { id: string; name: string }

export interface NotConnected extends KnownDisplay {
  workspaces: string[];
  layout: boolean;
  gaps: boolean;
  bar: boolean;
}

export function knownDisplays(): KnownDisplay[] {
  try {
    const value = JSON.parse(remembered(KEY) ?? "[]") as unknown;
    return Array.isArray(value)
      ? value.filter((entry): entry is KnownDisplay => !!entry && typeof entry.id === "string" && typeof entry.name === "string")
      : [];
  } catch {
    return [];
  }
}

/** Records the connected displays on this computer, so their settings can be listed while they're unplugged. */
export function noteDisplays(displays: Displays): KnownDisplay[] {
  const known = knownDisplays();
  let changed = false;
  for (const display of displays) {
    const index = known.findIndex((entry) => entry.id === display.id);
    if (index < 0) known.push({ id: display.id, name: display.name });
    else if (known[index].name === display.name) continue;
    else known[index] = { id: display.id, name: display.name };
    changed = true;
  }
  if (changed) remember(KEY, JSON.stringify(known));
  return known;
}

export function forgetKnownDisplay(id: string) {
  remember(KEY, JSON.stringify(knownDisplays().filter((entry) => entry.id !== id)));
}

function names(display: KnownDisplay, wanted: string) {
  return wanted === display.id || wanted.toLowerCase() === display.name.toLowerCase();
}

/** Displays that aren't connected now and still have settings: Workspaces placed on them, their own layout or gaps, or bar settings. */
export function notConnected(known: KnownDisplay[], status: ManagementStatus, tiling: TilingSettings | null, rows: NamedWorkspace[], barKept: string[] = []): NotConnected[] {
  const unnamed = barKept.filter((id) => !known.some((display) => display.id === id)).map((id) => ({ id, name: id }));
  return [...known, ...unnamed]
    .filter((display) => !status.displays.some((screen) => screen.id === display.id))
    .map((display) => {
      const rule = tiling?.displays?.find((entry) => entry.id === display.id
        || (!entry.id && !!entry.name && entry.name.toLowerCase() === display.name.toLowerCase()));
      return {
        ...display,
        workspaces: rows.filter((row) => row.display && !matchDisplay(row.display, status.displays) && names(display, row.display)).map((row) => row.name),
        layout: rule?.layout !== undefined,
        gaps: rule?.inner !== undefined || rule?.outer !== undefined,
        bar: barKept.includes(display.id),
      };
    })
    .filter((display) => display.workspaces.length || display.layout || display.gaps || display.bar);
}

/** Removes what tiling.toml keeps for a display: its own layout and gaps. */
export function forgetRule(settings: TilingSettings, display: KnownDisplay): TilingSettings {
  const rules = (settings.displays ?? []).filter((entry) => !(entry.id === display.id
    || (!entry.id && !!entry.name && entry.name.toLowerCase() === display.name.toLowerCase())));
  if (rules.length) return { ...settings, displays: rules };
  const next = { ...settings };
  delete next.displays;
  return next;
}
