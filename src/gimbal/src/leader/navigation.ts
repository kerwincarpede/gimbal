import { PLATFORMS, PLATFORM_NAMES, targetProblem } from "../runtime/types";
import type { MenuItem } from "./types";

/** What one key press does in an open menu. */
export type Step =
  | { kind: "enter"; path: string[] }
  | { kind: "run"; keys: string[]; label: string }
  | { kind: "up"; path: string[] }
  | { kind: "cancel" }
  | { kind: "help" }
  | { kind: "unknown"; key: string };

/** The items shown at `path`, or null when the path no longer exists. */
export function itemsAt(items: MenuItem[], path: string[]): MenuItem[] | null {
  let current = items;
  for (const key of path) {
    const next = current.find((item) => item.key === key);
    if (!next || next.type !== "submenu") return null;
    current = next.items;
  }
  return current;
}

/** The labels from the root to `path`, for the breadcrumbs. */
export function breadcrumbs(items: MenuItem[], path: string[]): string[] {
  const labels: string[] = [];
  let current = items;
  for (const key of path) {
    const next = current.find((item) => item.key === key);
    if (!next || next.type !== "submenu") break;
    labels.push(next.label);
    current = next.items;
  }
  return labels;
}

/** Keys that only modify another key, such as Shift while typing `?`. */
const MODIFIER_KEYS = new Set(["Shift", "Control", "Alt", "Meta", "AltGraph", "CapsLock", "OS", "Super", "Hyper", "Fn"]);

/** Whether `key` only modifies another key, so a menu should ignore it. */
export function isModifierKey(key: string): boolean {
  return MODIFIER_KEYS.has(key);
}

/** What pressing `key` at `path` does. Never runs anything itself. */
export function step(items: MenuItem[], path: string[], key: string): Step {
  if (key === "Escape") return { kind: "cancel" };
  if (key === "?") return { kind: "help" };
  if (key === "Backspace") return path.length ? { kind: "up", path: path.slice(0, -1) } : { kind: "cancel" };
  const here = itemsAt(items, path) ?? [];
  const item = here.find((candidate) => candidate.key === key);
  if (!item) return { kind: "unknown", key };
  if (item.type === "submenu") return { kind: "enter", path: [...path, key] };
  return { kind: "run", keys: [...path, key], label: itemLabel(item) };
}

/** The label a menu shows for `item`, with `…` after a submenu's. */
export function itemLabel(item: MenuItem): string {
  switch (item.type) {
    case "action":
      return item.action.label;
    case "workspace":
      return item.label;
    case "submenu":
      return `${item.label} …`;
  }
}

/**
 * Why `items` cannot be saved, or null. Mirrors `validate` in leader/model.rs.
 * With the saved workspace profile IDs, a workspace item whose profile was
 * removed is refused too, so it is fixed before it reaches the overlay.
 */
export function menuProblem(items: MenuItem[], profileIds?: ReadonlySet<string>): string | null {
  const seen = new Set<string>();
  for (const item of items) {
    if ([...item.key].length !== 1 || !item.key.trim()) return `"${item.key}" is not a single key.`;
    if (["?", "Escape", "Backspace"].includes(item.key)) return `${item.key} is kept for help, cancel and going up.`;
    if (seen.has(item.key)) return `Two items in one menu use ${item.key}.`;
    seen.add(item.key);
    if (item.type === "submenu") {
      if (!item.label.trim()) return "Give the menu a label.";
      const nested = menuProblem(item.items, profileIds);
      if (nested) return nested;
    } else if (item.type === "workspace") {
      if (!item.label.trim()) return "Give the action a label.";
      if (!item.profileId.trim()) return `${item.label}: choose a workspace profile.`;
      if (profileIds && !profileIds.has(item.profileId)) {
        return `${item.label}: its workspace profile was removed. Choose another profile.`;
      }
    } else if (!item.action.label.trim()) {
      return "Give the action a label.";
    } else {
      for (const platform of PLATFORMS) {
        const target = item.action.targets[platform];
        if (target.type === "url" && /^raycast:/i.test(target.url) && !/^raycast:\/\/[^/?#\s]/i.test(target.url)) {
          return "Paste the full Raycast deeplink.";
        }
        const problem = targetProblem(target, platform);
        if (problem) return `${item.action.label} on ${PLATFORM_NAMES[platform]}: ${problem}`;
      }
    }
  }
  return null;
}
