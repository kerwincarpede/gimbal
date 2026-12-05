import { forget, remembered } from "../../leader/storage";
import { liveWorkspaces, type KnownDisplay, type ManagementStatus, type NamedWorkspace, type WorkspaceSnapshot } from "../api";
import { displayLabel, matchDisplay } from "../presentation";
import type { TilingSettings } from "../tiling";

export type { KnownDisplay } from "../api";

const EARLIER_KEY = "nimble.workspaces.knownDisplays";

export interface NotConnected extends KnownDisplay {
  workspaces: string[];
  layout: boolean;
  gaps: boolean;
  bar: boolean;
}

let moving: Promise<WorkspaceSnapshot | null> | null = null;
let carried: KnownDisplay[] = [];

function earlierDisplays(): KnownDisplay[] {
  try {
    const value = JSON.parse(remembered(EARLIER_KEY) ?? "[]") as unknown;
    return Array.isArray(value)
      ? value.filter((entry): entry is KnownDisplay => !!entry && typeof entry.id === "string" && typeof entry.name === "string")
      : [];
  } catch {
    return [];
  }
}

export function moveEarlierDisplays(): Promise<WorkspaceSnapshot | null> {
  if (moving) return moving;
  if (remembered(EARLIER_KEY) === null) return Promise.resolve(null);
  const earlier = earlierDisplays();
  if (!earlier.length) {
    forget(EARLIER_KEY);
    return Promise.resolve(null);
  }
  carried = earlier;
  const started = liveWorkspaces({ kind: "manage", action: { rememberDisplays: earlier } }).then((snapshot) => {
    forget(EARLIER_KEY);
    return snapshot;
  });
  moving = started.catch(() => {
    moving = null;
    return null;
  });
  return moving;
}

export function knownDisplays(status: ManagementStatus): KnownDisplay[] {
  return status.knownDisplays ?? [];
}

export function noteDisplays(status: ManagementStatus): KnownDisplay[] {
  void moveEarlierDisplays();
  const known = [...knownDisplays(status)];
  for (const display of carried) {
    if (!known.some((entry) => entry.id === display.id)) known.push(display);
  }
  for (const display of status.displays) {
    const index = known.findIndex((entry) => entry.id === display.id);
    if (index < 0) known.push({ id: display.id, name: display.name });
    else if (known[index].name !== display.name) known[index] = { id: display.id, name: display.name };
  }
  return known;
}

export function forgetKnownDisplay(id: string): Promise<WorkspaceSnapshot> {
  carried = carried.filter((entry) => entry.id !== id);
  return liveWorkspaces({ kind: "manage", action: { forgetDisplay: id } });
}

function ownsName(display: KnownDisplay, wanted: string, known: KnownDisplay[]) {
  const label = displayLabel(wanted);
  return !!label && label === displayLabel(display.name)
    && !known.some((other) => other.id !== display.id && displayLabel(other.name) === label);
}

export function notConnected(known: KnownDisplay[], status: ManagementStatus, tiling: TilingSettings | null, rows: NamedWorkspace[], barKept: string[] = []): NotConnected[] {
  const unnamed = barKept.filter((id) => !known.some((display) => display.id === id)).map((id) => ({ id, name: id }));
  const all = [...known, ...status.displays, ...unnamed];
  return [...known, ...unnamed]
    .filter((display) => !status.displays.some((screen) => screen.id === display.id))
    .map((display) => {
      const rule = tiling?.displays?.find((entry) => entry.id === display.id)
        ?? tiling?.displays?.find((entry) => entry.id === undefined && !!entry.name && ownsName(display, entry.name, all));
      return {
        ...display,
        workspaces: rows.filter((row) => {
          const wanted = row.display;
          if (!wanted || matchDisplay(wanted, status.displays)) return false;
          const byId = all.find((entry) => entry.id === wanted);
          return byId ? byId.id === display.id : ownsName(display, wanted, all);
        }).map((row) => row.name),
        layout: rule?.layout !== undefined,
        gaps: rule?.inner !== undefined || rule?.outer !== undefined,
        bar: barKept.includes(display.id),
      };
    })
    .filter((display) => display.workspaces.length || display.layout || display.gaps || display.bar);
}

export function forgetRule(settings: TilingSettings, display: KnownDisplay, all: KnownDisplay[]): TilingSettings {
  const rules = (settings.displays ?? []).filter((entry) => !(entry.id === display.id
    || (entry.id === undefined && !!entry.name && ownsName(display, entry.name, all))));
  if (rules.length) return { ...settings, displays: rules };
  const next = { ...settings };
  delete next.displays;
  return next;
}
