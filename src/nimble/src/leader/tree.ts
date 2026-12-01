import type { MenuItem } from "./types";

let counter = 0;

/** A new action ID, unique within this session and across saved files. */
export function newActionId(): string {
  counter += 1;
  return `action-${Date.now().toString(36)}-${counter}`;
}

/** The first letter or digit no sibling uses yet. */
export function freeKey(items: MenuItem[]): string {
  const used = new Set(items.map((item) => item.key));
  return [..."abcdefghijklmnopqrstuvwxyz0123456789"].find((k) => !used.has(k)) ?? "";
}

/** Replaces the items at `path` in `items`. */
export function replaceAt(items: MenuItem[], path: string[], next: MenuItem[]): MenuItem[] {
  if (!path.length) return next;
  const [head, ...rest] = path;
  return items.map((item) =>
    item.key === head && item.type === "submenu" ? { ...item, items: replaceAt(item.items, rest, next) } : item,
  );
}

/** Whether the path is at or below the given submenu. */
export function isBelow(path: string[], submenu: string[]): boolean {
  return submenu.every((key, index) => path[index] === key);
}

/** Copies a branch with fresh IDs for all actions below it. */
export function duplicateItem(item: MenuItem): MenuItem {
  switch (item.type) {
    case "action":
      return { ...item, action: { ...item.action, id: newActionId() } };
    case "workspace":
    case "bench":
      return { ...item };
    case "submenu":
      return { ...item, items: item.items.map(duplicateItem) };
  }
}
