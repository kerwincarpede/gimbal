import type { KeyboardEvent } from "react";
import { itemsAt } from "./navigation";
import type { LeaderTrigger, MenuItem, TriggerMode } from "./types";

export const NATIVE_KEYS = /^(Tab|Space|MetaRight|F([1-9]|1[0-2]))$/;
const MODIFIERS = /^(Shift|Control|Alt|Meta)(Left|Right)$/;

/** The physical key names shared by the shortcut and native backends. */
export function recordedKey(event: KeyboardEvent, mode: TriggerMode): string | null {
  if (mode !== "shortcut") {
    return !event.ctrlKey && !event.altKey && !event.shiftKey && (!event.metaKey || event.code === "MetaRight")
      && NATIVE_KEYS.test(event.code) ? event.code : null;
  }
  if (!event.code || event.code === "Unidentified" || MODIFIERS.test(event.code)) return null;
  const modifiers = [
    event.ctrlKey && "Control",
    event.altKey && "Alt",
    event.shiftKey && "Shift",
    event.metaKey && "Super",
  ];
  return [...modifiers.filter(Boolean), event.code].join("+");
}

/** A readable key label for recorded physical keys and old shortcut names. */
export function triggerLabel(key: string): string {
  return key.replace(/^MetaRight$/, "Right Command").replaceAll(/\bKey([A-Z])\b|\bDigit([0-9])\b/g, "$1$2");
}

export interface MenuDestination {
  path: string[];
  label: string;
}

/** All submenu destinations, with breadcrumbs distinguishing identical labels. */
export function destinations(items: MenuItem[], path: string[] = [], label = "Root"): MenuDestination[] {
  return [
    { path, label },
    ...items.flatMap((item) => item.type === "submenu"
      ? destinations(item.items, [...path, item.key], `${label} › ${item.label}`)
      : []),
  ];
}

function identity(key: string): string {
  const aliases: Record<string, string> = { ctrl: "control", option: "alt", cmd: "super", command: "super" };
  return triggerLabel(key).toLowerCase().split("+").map((part) => aliases[part] ?? part).sort().join("+");
}

/** Incomplete, duplicate and stale bindings are reported before saving. */
export function triggerProblem(triggers: LeaderTrigger[], items: MenuItem[]): string | null {
  const seen = new Set<string>();
  for (const trigger of triggers) {
    if (!trigger.key) return "Record a key for each leader.";
    const key = identity(trigger.key);
    if (key.split("+").some((part) => ["escape", "esc", "backspace", "?"].includes(part))) {
      return `${triggerLabel(trigger.key)} is reserved for menu navigation.`;
    }
    if (seen.has(key)) return `Two triggers use ${triggerLabel(trigger.key)}.`;
    seen.add(key);
    if (trigger.mode !== "shortcut" && !NATIVE_KEYS.test(trigger.key)) return "Record a supported key for tap or hold.";
    if (trigger.mode === "hold" && (!Number.isInteger(trigger.holdMs) || trigger.holdMs < 1 || trigger.holdMs > 5000)) {
      return "Set the hold threshold between 1 ms and 5000 ms.";
    }
    if (!itemsAt(items, trigger.path)) return `The menu for ${triggerLabel(trigger.key)} could not be found.`;
  }
  return null;
}
