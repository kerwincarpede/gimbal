import { PLATFORMS, PLATFORM_NAMES, targetProblem } from "../runtime/types";
import type { Profile } from "../workspace/api";
import { menuKeyProblem } from "./menuKeys";
import type { MenuItem } from "./types";

export type Step =
  | { kind: "enter"; path: string[] }
  | { kind: "run"; keys: string[]; label: string }
  | { kind: "up"; path: string[] }
  | { kind: "cancel" }
  | { kind: "help" }
  | { kind: "unknown"; key: string };

export function itemsAt(items: MenuItem[], path: string[]): MenuItem[] | null {
  let current = items;
  for (const key of path) {
    const next = current.find((item) => item.key === key);
    if (!next || next.type !== "submenu") return null;
    current = next.items;
  }
  return current;
}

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

const MODIFIER_KEYS = new Set(["Shift", "Control", "Alt", "Meta", "AltGraph", "CapsLock", "OS", "Super", "Hyper", "Fn"]);

export function isModifierKey(key: string): boolean {
  return MODIFIER_KEYS.has(key);
}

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

export function itemLabel(item: MenuItem): string {
  switch (item.type) {
    case "action":
      return item.action.label;
    case "workspace":
    case "bench":
      return item.label;
    case "submenu":
      return `${item.label} …`;
  }
}

export function restorable(profile: Profile): boolean {
  return (profile.layouts ?? []).some((layout) => layout.placements.length > 0) || !!profile.waylandCommand;
}

export function menuProblem(items: MenuItem[], profiles?: readonly Profile[]): string | null {
  const seen = new Set<string>();
  for (const item of items) {
    const keyProblem = menuKeyProblem(item.key);
    if (keyProblem) return keyProblem;
    if (seen.has(item.key)) return `Two items in one menu use ${item.key}.`;
    seen.add(item.key);
    if (item.type === "submenu") {
      if (!item.label.trim()) return "Give the menu a label.";
      const nested = menuProblem(item.items, profiles);
      if (nested) return nested;
    } else if (item.type === "bench") {
      if (!item.label.trim()) return "Give the action a label.";
    } else if (item.type === "workspace") {
      if (!item.label.trim()) return "Give the action a label.";
      if (!item.profileId.trim()) return `${item.label}: choose a Bench.`;
      if (profiles) {
        const profile = profiles.find(({ id }) => id === item.profileId);
        if (!profile) return `${item.label}: its Bench was removed. Choose another one.`;
        if (item.mode === "restore" && !restorable(profile)) {
          return `${item.label}: ${profile.name} has no window layout to rearrange. Add one in Benches, or choose Launch.`;
        }
      }
    } else if (!item.action.label.trim()) {
      return "Give the action a label.";
    } else {
      for (const platform of PLATFORMS) {
        const target = item.action.targets[platform];
        const links = target.type === "url" ? [target.url] : target.type === "urls" ? target.urls : [];
        if (links.some((url) => /^raycast:/i.test(url) && !/^raycast:\/\/[^/?#\s]/i.test(url))) {
          return "Paste the full Raycast deeplink.";
        }
        const problem = targetProblem(target, platform);
        if (problem) return `${item.action.label} on ${PLATFORM_NAMES[platform]}: ${problem}`;
      }
    }
  }
  return null;
}
