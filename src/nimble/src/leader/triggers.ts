import type { KeyboardEvent } from "react";
import { HYPER_PARTS, keyLabel } from "../app/keys";
import { seconds } from "../app/format";
import type { Platform } from "../runtime/types";
import type { Profile } from "../workspace/api";
import { menuProblem } from "./navigation";
import { capsLockTapAvailable, hyperAttentionReason, hyperConfigFromStatus, hyperTakesKey } from "./hyperOptions";
import { hyperShortcutKey } from "./hyperShortcuts";
import { DEFAULT_HOLD_MS, type HyperStatus, type Leader, type LeaderStatus, type MenuItem, type Trigger, type TriggerMode } from "./types";

/** The trigger key a leader uses to open on a Caps Lock tap. Mirrors `CAPS_LOCK` in leader/hyper.rs. */
export const CAPS_LOCK = "CapsLock";
const MODIFIERS = /^(Shift|Control|Alt|Meta)(Left|Right)$/;
const FUNCTION_KEYS = Array.from({ length: 24 }, (_, index) => `F${index + 1}`);
const COMMON_NATIVE_KEYS = ["Tab", "Space", "MetaRight", "AltRight", "ControlRight"];
const MAC_NATIVE_KEYS = [...COMMON_NATIVE_KEYS, ...FUNCTION_KEYS.slice(0, 19)];
const PC_NATIVE_KEYS = [...COMMON_NATIVE_KEYS, "ContextMenu", "Insert", "Pause", "ScrollLock", ...FUNCTION_KEYS];
const NATIVE_KEYS: Record<Platform, readonly string[]> = {
  macos: MAC_NATIVE_KEYS,
  windows: PC_NATIVE_KEYS,
  linux: PC_NATIVE_KEYS,
};
const NATIVE_ONLY = new Set(["MetaRight", "AltRight", "ControlRight", "ContextMenu", CAPS_LOCK]);

/** Keys that Tap or Hold can record but that cannot be global shortcuts. */
export function nativeOnly(key: string): boolean {
  return NATIVE_ONLY.has(key);
}

/** The key choices available to a native recorder on this desktop. */
export function nativeKeyHelp(platform: Platform): string {
  const [meta, alt, control] = ["MetaRight", "AltRight", "ControlRight"].map((key) => keyLabel(key, platform));
  if (platform === "macos") return `Use Tab, Space, F1 to F19, ${meta}, ${alt} or ${control}.`;
  return `Use Tab, Space, F1 to F24, ${meta}, ${alt}, ${control}, Menu, Insert, Pause or Scroll Lock.`;
}

/** The hold slider's range and the fader for hints, in milliseconds. */
export const HOLD_RANGE = { min: 100, max: 1000, step: 50 } as const;
export const HINT_RANGE = { min: 500, max: 5000, step: 100 } as const;

/** The physical key names shared by the shortcut and native backends. */
export function recordedKey(event: Pick<KeyboardEvent, "code" | "key" | "ctrlKey" | "altKey" | "shiftKey" | "metaKey">, mode: TriggerMode): string | null {
  if (mode !== "shortcut") {
    const ownControl = event.code === "ControlRight" || (event.code === "AltRight" && event.key === "AltGraph");
    const bare = (!event.ctrlKey || ownControl) && (!event.altKey || event.code === "AltRight")
      && !event.shiftKey && (!event.metaKey || event.code === "MetaRight");
    return bare && (PC_NATIVE_KEYS.includes(event.code) || event.code === CAPS_LOCK) ? event.code : null;
  }
  if (!event.code || event.code === "Unidentified" || MODIFIERS.test(event.code)) return null;
  const modifiers = [
    event.ctrlKey && "Control",
    event.altKey && "Alt",
    event.shiftKey && "Shift",
    event.metaKey && "Super",
  ];
  // Keep the short spelling when the shortcut contains all four Hyper modifiers.
  if (modifiers.every(Boolean)) return `Hyper+${event.code}`;
  return [...modifiers.filter(Boolean), event.code].join("+");
}

/** The keys Tap and Hold offer in one click, without recording. */
export function quickKeys(platform: Platform, hyper = false): string[] {
  return [...NATIVE_KEYS[platform], ...(hyper ? [CAPS_LOCK] : [])];
}

/** "Tap Right ⌘", "Hold Tab", "⌃⌥Space": how a trigger is pressed. */
export function triggerPhrase(trigger: Trigger, platform: Platform): string {
  if (trigger.mode === "hyper") return "Hyper";
  if (!trigger.key) return "No key yet";
  const label = keyLabel(trigger.key, platform);
  if (trigger.mode === "tap") return `Tap ${label}`;
  if (trigger.mode === "hold") return `Hold ${label}`;
  return label;
}

/**
 * How to use a leader's key, in a sentence: "Tap Right ⌘ on its own to open
 * this menu, then press a key below." `hyperKey` is the Hyper key's cap, when
 * this computer has one.
 */
export function triggerHelp(trigger: Trigger, platform: Platform, hyperKey?: string): string {
  if (trigger.mode === "hyper") return `Hold ${hyperKey ?? "Hyper"} and press a key below to run its shortcut or open its menu.`;
  if (!trigger.key) return "Give this leader a key to open its menu.";
  const label = keyLabel(trigger.key, platform);
  const then = "to open this menu, then press a key below.";
  if (trigger.mode === "tap") return `Tap ${label} on its own ${then}`;
  if (trigger.mode === "hold") return `Hold ${label} for ${seconds(trigger.holdMs)} ${then}`;
  return `Press ${label} ${then}`;
}

/** "Tap", "Hold 0.3 s" or "Shortcut", for a leader's row. */
export function modeWord(trigger: Trigger): string {
  if (trigger.mode === "hyper") return "Hold Hyper + key";
  if (trigger.mode === "tap") return "Tap";
  if (trigger.mode === "hold") return `Hold ${seconds(trigger.holdMs)}`;
  return "Shortcut";
}

/** The plain line under each way a leader opens. */
export const MODE_HELP: Record<TriggerMode, string> = {
  tap: "Press and release the key on its own. Used with other keys, it types as normal.",
  hold: "Hold the key to open the menu. A short press still types it.",
  shortcut: "A key combination. Works on every desktop, including Wayland.",
  hyper: "Hold Hyper and press an assigned key to run its action or open its menu.",
};

/** Every item in a menu tree, submenus included. */
export function countItems(items: MenuItem[]): number {
  return items.reduce((total, item) => total + 1 + (item.type === "submenu" ? countItems(item.items) : 0), 0);
}

/** "Tap · 14 items" or "Hold 0.3 s · empty". */
export function leaderSummary(leader: Leader): string {
  const count = countItems(leader.items);
  return `${modeWord(leader.trigger)} · ${count ? `${count} item${count === 1 ? "" : "s"}` : "empty"}`;
}

/** Normalises spellings so `Ctrl+Option+K` and `Control+Alt+KeyK` match. */
function identity(key: string): string {
  const aliases: Record<string, string> = { ctrl: "control", option: "alt", cmd: "super", command: "super", meta: "super" };
  return key
    .replace(/\bKey([A-Z])\b|\bDigit([0-9])\b/g, "$1$2")
    .toLowerCase()
    .split("+")
    .flatMap((part) => (part === "hyper" ? HYPER_PARTS.map((mod) => mod.toLowerCase()) : [aliases[part] ?? part]))
    .sort()
    .join("+");
}

/** The leaders whose key another leader uses too. */
export function conflicts(leaders: Leader[]): Set<string> {
  const byKey = new Map<string, string[]>();
  for (const leader of leaders) {
    const keys = leader.trigger.mode === "hyper"
      ? leader.items.flatMap((item) => ["Hyper", "Control+Alt+Super"].map((mods) => `${mods}+${hyperShortcutKey(item.key) ?? item.key}`))
      : leader.trigger.key ? [leader.trigger.key] : [];
    for (const chord of keys) {
      const key = identity(chord);
      byKey.set(key, [...(byKey.get(key) ?? []), leader.id]);
    }
  }
  return new Set([...byKey.values()].filter((ids) => ids.length > 1).flat());
}

/** Why one leader's key cannot be used on this desktop, or null. */
export function triggerProblem(trigger: Trigger, platform: Platform, wayland = false, hyper?: HyperStatus): string | null {
  const problem = portableTriggerProblem(trigger, platform);
  if (problem || !trigger.key || trigger.mode === "shortcut" || trigger.mode === "hyper") return problem;
  if (wayland) return "Tap and Hold need X11. Choose Shortcut on Wayland.";
  if (trigger.key === CAPS_LOCK && !capsLockTapAvailable(hyper)) {
    return "To tap Caps Lock for a leader, choose Caps Lock as the Hyper Key and set Quick Press to Does Nothing.";
  }
  if (hyper?.supported && hyperTakesKey(hyperConfigFromStatus(hyper), trigger, platform)) {
    return `${keyLabel(trigger.key, platform)} is reserved for Hyper. Choose another key for this leader.`;
  }
  if (trigger.key !== CAPS_LOCK && !NATIVE_KEYS[platform].includes(trigger.key)) {
    return `${keyLabel(trigger.key, platform)} cannot be captured for Tap or Hold on this desktop. ${nativeKeyHelp(platform)}`;
  }
  return null;
}

/** Why a saved Caps Lock Tap leader cannot open on this computer, if known. */
export function capsLockTapStatusProblem(trigger: Trigger, platform: Platform, wayland: boolean, status: LeaderStatus | null): string | null {
  if (trigger.key !== CAPS_LOCK || trigger.mode !== "tap" || !status) return null;
  return triggerProblem(trigger, platform, wayland, status.hyper)
    ?? (status.hyper ? hyperAttentionReason(status.hyper, status.nativeInput, platform) : null);
}

// Leader settings can be shared across computers with different capture support.
function portableTriggerProblem(trigger: Trigger, platform: Platform): string | null {
  if (trigger.mode === "hyper") return null;
  if (!trigger.key) return null;
  const parts = identity(trigger.key).split("+");
  if (parts.some((part) => ["escape", "esc", "backspace", "?"].includes(part))) {
    return `${keyLabel(trigger.key, platform)} is kept for closing and going back in menus.`;
  }
  if (trigger.mode !== "shortcut" && trigger.key !== CAPS_LOCK && !PC_NATIVE_KEYS.includes(trigger.key)) {
    return `Tap and Hold work with keys this desktop can capture. ${nativeKeyHelp(platform)} Choose Shortcut for other keys.`;
  }
  if (trigger.key === CAPS_LOCK && trigger.mode !== "tap") {
    return "Caps Lock opens a leader with Tap. Held with another key, it is Hyper.";
  }
  if (trigger.mode === "hold" && (!Number.isInteger(trigger.holdMs) || trigger.holdMs < 1 || trigger.holdMs > 5000)) {
    return "Set how long to hold between 0.1 s and 1 s.";
  }
  return null;
}

/**
 * Why the leaders cannot be saved, or null: a missing name, two leaders on
 * one key, a key they cannot use, or a menu problem.
 */
export function leadersProblem(leaders: Leader[], platform: Platform, profiles?: readonly Profile[]): string | null {
  const ids = new Set<string>();
  for (const leader of leaders) {
    if (!leader.id || ids.has(leader.id)) return "Each leader needs its own ID.";
    ids.add(leader.id);
    if (!leader.name.trim()) return "Name each leader.";
    const trigger = portableTriggerProblem(leader.trigger, platform);
    if (trigger) return `${leader.name}: ${trigger}`;
    if (leader.trigger.mode === "hyper" && leader.items.some((item) => !hyperShortcutKey(item.key))) {
      return `${leader.name}: use a letter, number, unshifted punctuation or a named key for a Hyper shortcut.`;
    }
    const menu = menuProblem(leader.items, profiles);
    if (menu) return `${leader.name}: ${menu}`;
  }
  const clash = leaders.find((leader) => conflicts(leaders).has(leader.id));
  if (clash?.trigger.mode === "hyper") return "A Hyper shortcut uses a key already assigned to another shortcut. Change one of them.";
  if (clash) return `Two leaders use ${keyLabel(clash.trigger.key, platform)}. Give one of them another key.`;
  return null;
}

/** A key path from a leader to a bench item. */
export interface WorkspacePath {
  leader: Leader;
  keys: string[];
  mode: "activate" | "switch" | "restore";
}

/** Every key path that launches or rearranges `profileId`. */
export function workspacePaths(leaders: Leader[], profileId: string): WorkspacePath[] {
  const found: WorkspacePath[] = [];
  const walk = (leader: Leader, items: MenuItem[], keys: string[]) => {
    for (const item of items) {
      if (item.type === "workspace" && item.profileId === profileId) found.push({ leader, keys: [...keys, item.key], mode: item.mode });
      if (item.type === "submenu") walk(leader, item.items, [...keys, item.key]);
    }
  };
  for (const leader of leaders) walk(leader, leader.items, []);
  return found;
}

/** Every menu in a leader, as a path and its breadcrumb label. */
export function menusOf(items: MenuItem[], path: string[] = [], label = "Top of the menu"): { path: string[]; label: string }[] {
  return [
    { path, label },
    ...items.flatMap((item) => item.type === "submenu"
      ? menusOf(item.items, [...path, item.key], path.length ? `${label} › ${item.label}` : item.label)
      : []),
  ];
}

/** The first letter of `name` no item at this level uses, else the first free letter. */
export function suggestKey(name: string, taken: Iterable<string>): string | null {
  const used = new Set(taken);
  return [...name.toLowerCase().replace(/[^a-z0-9]/g, ""), ..."abcdefghijklmnopqrstuvwxyz0123456789"].find((key) => !used.has(key)) ?? null;
}

/** Leaders that suit this computer, in the order they are offered. */
export function suggestedTriggers(platform: Platform, native: boolean, shortcuts: string[], hyper?: HyperStatus): Trigger[] {
  const nativeOnes: Trigger[] = platform === "macos"
    ? [{ key: "MetaRight", mode: "tap", holdMs: DEFAULT_HOLD_MS }, { key: "Space", mode: "hold", holdMs: DEFAULT_HOLD_MS }, { key: "F12", mode: "tap", holdMs: DEFAULT_HOLD_MS }]
    : [{ key: "Space", mode: "hold", holdMs: DEFAULT_HOLD_MS }, { key: "F12", mode: "tap", holdMs: DEFAULT_HOLD_MS }, { key: "MetaRight", mode: "tap", holdMs: DEFAULT_HOLD_MS }];
  const combos: Trigger[] = shortcuts.slice(0, 3).map((key) => ({ key, mode: "shortcut", holdMs: DEFAULT_HOLD_MS }));
  return [...(native ? nativeOnes.filter((trigger) => !triggerProblem(trigger, platform, false, hyper)) : []), ...combos];
}
