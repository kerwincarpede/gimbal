import { blankTarget, unavailableTargets, type Platform } from "../runtime/types";
import { duplicateItem, newActionId, replaceAt } from "./tree";
import type { MenuItem, WorkspaceMode } from "./types";

export { RESERVED_ITEM_KEYS, keyCap } from "./menuKeys";

/** What a key does, as the keyboard map colours it. */
export type Kind = "app" | "folder" | "url" | "cmd" | "launch" | "switch" | "rearrange" | "back" | "reapply" | "menu";

export const KINDS: { kind: Kind; does: string; name: string }[] = [
  { kind: "app", does: "Open app", name: "App" },
  { kind: "folder", does: "Open folder", name: "Folder" },
  { kind: "url", does: "Open website", name: "Website" },
  { kind: "cmd", does: "Run command", name: "Command" },
  { kind: "launch", does: "Launch Bench", name: "Launch" },
  { kind: "switch", does: "Switch Bench", name: "Switch" },
  { kind: "rearrange", does: "Rearrange windows", name: "Rearrange" },
  { kind: "back", does: "Previous Bench", name: "Previous" },
  { kind: "reapply", does: "Reapply Bench", name: "Reapply" },
  { kind: "menu", does: "Open menu", name: "Menu" },
];

/** The icon each kind uses. */
export const KIND_ICONS = {
  app: "app",
  folder: "folder",
  url: "url",
  cmd: "cmd",
  launch: "launch",
  switch: "launch",
  rearrange: "rearrange",
  back: "back",
  reapply: "rearrange",
  menu: "menu",
} as const;

const MODE_OF_KIND: Partial<Record<Kind, WorkspaceMode>> = {
  launch: "activate",
  switch: "switch",
  rearrange: "restore",
};

const WORKSPACE_PREFIX: Record<WorkspaceMode, { prefix: string; kind: Kind }> = {
  activate: { prefix: "Launch", kind: "launch" },
  switch: { prefix: "Switch", kind: "switch" },
  restore: { prefix: "Rearrange", kind: "rearrange" },
};

/** What `item` does on `platform`. An action not set up here counts as its first set-up type, else an app. */
export function kindOf(item: MenuItem, platform: Platform): Kind {
  if (item.type === "submenu") return "menu";
  if (item.type === "bench") return item.run === "reapply" ? "reapply" : "back";
  if (item.type === "workspace") {
    return item.mode === "restore" ? "rearrange" : item.mode === "switch" ? "switch" : "launch";
  }
  const here = item.action.targets[platform];
  const target = here.type !== "unavailable" ? here : Object.values(item.action.targets).find((t) => t.type !== "unavailable");
  switch (target?.type) {
    case "folder":
      return "folder";
    case "url":
    case "urls":
      return "url";
    case "command":
      return "cmd";
    default:
      return "app";
  }
}

/** The label a menu shows for `item`. */
export function labelOf(item: MenuItem): string {
  return item.type === "action" ? item.action.label : item.label;
}

function defaultLabel(kind: Kind): string {
  return kind === "menu" ? "New menu" : KINDS.find((k) => k.kind === kind)!.does;
}

/** Every default label an older version could have left on an item of any kind. */
const GENERIC_LABELS = new Set([
  ...KINDS.map((k) => k.does),
  "Launch workspace", "Launch bench", "Switch bench", "Previous bench", "Reapply bench",
  defaultLabel("menu"),
]);

/** Whether an edit may rename `item`. A blank label follows; missing ownership is a legacy item, which follows only with a generic default. Consult it only in edit handlers. */
export function followsTarget(item: MenuItem): boolean {
  const label = labelOf(item);
  return !label.trim() || (item.autoLabel ?? GENERIC_LABELS.has(label));
}

export function namedItem(item: MenuItem, label: string, autoLabel: boolean): MenuItem {
  return item.type === "action" ? { ...item, autoLabel, action: { ...item.action, label } } : { ...item, autoLabel, label };
}

export function workspaceLabel(mode: WorkspaceMode, name?: string): string {
  const { prefix, kind } = WORKSPACE_PREFIX[mode];
  return name ? `${prefix} ${name}` : defaultLabel(kind);
}

/** A new item of `kind` on `key`, set up for this computer. */
export function newItem(kind: Kind, key: string, platform: Platform, label?: string): MenuItem {
  const name = label ?? defaultLabel(kind);
  const autoLabel = label === undefined;
  switch (kind) {
    case "menu":
      return { type: "submenu", key, autoLabel, label: name, items: [] };
    case "launch":
    case "switch":
    case "rearrange":
      return { type: "workspace", key, autoLabel, label: name, profileId: "", mode: MODE_OF_KIND[kind]! };
    case "back":
    case "reapply":
      return { type: "bench", key, autoLabel, label: name, run: kind };
    default: {
      const type = kind === "cmd" ? "command" : kind;
      return { type: "action", key, autoLabel, action: { id: newActionId(), label: name, targets: { ...unavailableTargets(), [platform]: blankTarget(type, platform) } } };
    }
  }
}

/** Change kind without dropping an explicit name or another computer's target. */
export function convertItem(item: MenuItem, kind: Kind, platform: Platform, workspaceName?: string): MenuItem {
  if (kindOf(item, platform) === kind) return item;
  const auto = followsTarget(item);
  const mode = MODE_OF_KIND[kind];
  if (item.type === "workspace" && mode) {
    return { ...item, mode, autoLabel: auto, label: auto ? workspaceLabel(mode, workspaceName) : item.label };
  }
  const fresh = newItem(kind, item.key, platform, auto ? undefined : labelOf(item));
  if (item.type === "action" && fresh.type === "action") {
    return { ...fresh, action: { ...fresh.action, id: item.action.id, targets: { ...item.action.targets, [platform]: fresh.action.targets[platform] } } };
  }
  return fresh;
}

/** The item at `path`, or undefined. */
export function itemAt(items: MenuItem[], path: string[]): MenuItem | undefined {
  let level = items;
  let found: MenuItem | undefined;
  for (const [index, key] of path.entries()) {
    found = level.find((item) => item.key === key);
    if (!found) return undefined;
    if (index < path.length - 1) {
      if (found.type !== "submenu") return undefined;
      level = found.items;
    }
  }
  return found;
}

/** Replaces the item at `path` (the first with its key at that level). */
export function updateAt(items: MenuItem[], path: string[], next: MenuItem): MenuItem[] {
  const [key, ...rest] = path;
  const index = items.findIndex((item) => item.key === key);
  if (index < 0) return items;
  const copy = [...items];
  const current = items[index];
  copy[index] = rest.length ? (current.type === "submenu" ? { ...current, items: updateAt(current.items, rest, next) } : current) : next;
  return copy;
}

/** Removes the item at `path`; returns the tree without it and the item. */
export function removeAt(items: MenuItem[], path: string[]): [MenuItem[], MenuItem | undefined] {
  const [key, ...rest] = path;
  const index = items.findIndex((item) => item.key === key);
  if (index < 0) return [items, undefined];
  const current = items[index];
  if (!rest.length) return [items.filter((_, i) => i !== index), current];
  if (current.type !== "submenu") return [items, undefined];
  const [inner, removed] = removeAt(current.items, rest);
  const copy = [...items];
  copy[index] = { ...current, items: inner };
  return [copy, removed];
}

/** Inserts `item` into the menu at `menu`, at `index` (the end when omitted). */
export function insertAt(items: MenuItem[], menu: string[], item: MenuItem, index?: number): MenuItem[] {
  if (!menu.length) {
    const copy = [...items];
    copy.splice(index ?? copy.length, 0, item);
    return copy;
  }
  const [key, ...rest] = menu;
  return items.map((current) => (current.key === key && current.type === "submenu" ? { ...current, items: insertAt(current.items, rest, item, index) } : current));
}

/** The first free letter or digit in `level`, preferring the first letters of `label`. */
export function freeKeyFor(level: MenuItem[], label = ""): string {
  const used = new Set(level.map((item) => item.key));
  return [...label.toLowerCase().replace(/[^a-z0-9]/g, ""), ..."abcdefghijklmnopqrstuvwxyz0123456789"].find((key) => !used.has(key)) ?? "";
}

/**
 * Moves the item at `from` into the menu at `menu`, at `index`. A key the
 * destination already uses is replaced by a free one. Returns the new tree
 * and the moved item's new path, or null when the move is impossible, such
 * as a menu into itself.
 */
export function moveTo(items: MenuItem[], from: string[], menu: string[], index: number): { items: MenuItem[]; path: string[] } | null {
  if (menu.length >= from.length && from.every((key, i) => menu[i] === key)) return null;
  const sameMenu = menu.length === from.length - 1 && menu.every((key, i) => from[i] === key);
  const level = menu.length ? itemAt(items, menu) : undefined;
  const siblings = menu.length ? (level?.type === "submenu" ? level.items : null) : items;
  if (!siblings) return null;
  const oldIndex = sameMenu ? siblings.findIndex((item) => item.key === from[from.length - 1]) : -1;
  const [without, moved] = removeAt(items, from);
  if (!moved) return null;
  const target = menu.length ? (itemAt(without, menu) as Extract<MenuItem, { type: "submenu" }>).items : without;
  const key = target.some((item) => item.key === moved.key) ? freeKeyFor(target, labelOf(moved)) : moved.key;
  if (!key) return null;
  const at = Math.max(0, Math.min(target.length, sameMenu && oldIndex < index ? index - 1 : index));
  return { items: insertAt(without, menu, { ...moved, key }, at), path: [...menu, key] };
}

/** Keys used by more than one item in `level`. */
export function duplicateKeys(level: MenuItem[]): Set<string> {
  const seen = new Set<string>();
  const twice = new Set<string>();
  for (const item of level) {
    if (seen.has(item.key)) twice.add(item.key);
    seen.add(item.key);
  }
  return twice;
}

/**
 * Moves the item on `from` in the menu at `menu` to `to`. When another item
 * already sits on `to`, the two swap keys. Returns null when nothing is on
 * `from` or the keys are the same.
 */
export function rekey(items: MenuItem[], menu: string[], from: string, to: string): { items: MenuItem[]; swapped: MenuItem | null } | null {
  const parent = menu.length ? itemAt(items, menu) : undefined;
  const siblings = menu.length ? (parent?.type === "submenu" ? parent.items : null) : items;
  if (!siblings || from === to || !to || !siblings.some((item) => item.key === from)) return null;
  const swapped = siblings.find((item) => item.key === to) ?? null;
  const next = siblings.map((item) => (item.key === from ? { ...item, key: to } : item.key === to ? { ...item, key: from } : item));
  return { items: replaceAt(items, menu, next), swapped };
}

/**
 * Where a pasted item lands in `siblings`: `wanted` when given and free,
 * else its own key when free, else a free key from its label. Empty when
 * the menu is full.
 */
export function pasteKey(siblings: MenuItem[], item: MenuItem, wanted?: string | null): string {
  const used = new Set(siblings.map((other) => other.key));
  if (wanted && !used.has(wanted)) return wanted;
  if (!used.has(item.key)) return item.key;
  return freeKeyFor(siblings, labelOf(item));
}

/** A copy of `item` on `key`, with fresh action IDs, for pasting. */
export function pasted(item: MenuItem, key: string): MenuItem {
  return { ...duplicateItem(item), key };
}
