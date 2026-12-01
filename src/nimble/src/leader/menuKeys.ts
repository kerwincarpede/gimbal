import type { Platform } from "../runtime/types";

/** Keys every menu keeps for closing, going back and hints. */
export const RESERVED_ITEM_KEYS = ["?", "Escape", "Backspace"];

/** The numpad keys a menu stores by their physical name, so `Numpad5` is not `5`. */
export const NUMPAD_KEYS = [
  ..."0123456789".split("").map((digit) => `Numpad${digit}`),
  "NumpadDecimal",
  "NumpadAdd",
  "NumpadSubtract",
  "NumpadMultiply",
  "NumpadDivide",
  "NumpadEnter",
  "NumpadEqual",
];

/**
 * Named keys a menu item can use besides one printable character: function,
 * editing, navigation, whitespace and numpad keys. Mirrors `MENU_KEY_NAMES`
 * in src-tauri/src/leader/model.rs.
 */
export const MENU_KEY_NAMES = [
  ...Array.from({ length: 24 }, (_, i) => `F${i + 1}`),
  "Insert",
  "Delete",
  "Home",
  "End",
  "PageUp",
  "PageDown",
  "ArrowUp",
  "ArrowDown",
  "ArrowLeft",
  "ArrowRight",
  "Tab",
  "Space",
  "Enter",
  ...NUMPAD_KEYS,
];

const NAMED = new Set(MENU_KEY_NAMES);
const NUMPAD = new Set(NUMPAD_KEYS);

/** Whether `key` is one of the named keys rather than a printable character. */
export function isNamedKey(key: string): boolean {
  return NAMED.has(key);
}

/** Whether `key` is reserved for help, cancel or going up in every menu. */
export function isReservedKey(key: string): boolean {
  return RESERVED_ITEM_KEYS.includes(key);
}

/** Why `key` cannot pick a menu item, or null. Mirrors `validate` in leader/model.rs. */
export function menuKeyProblem(key: string): string | null {
  if (isReservedKey(key)) return `${key} is kept for help, cancel and going up.`;
  if (isNamedKey(key)) return null;
  if ([...key].length !== 1 || !key.trim()) return `"${key}" is not a single key.`;
  return null;
}

/**
 * The menu key a key press means: the printed character, a named key such
 * as `F5` or `Tab`, `Space` for the space bar, or the physical name of a
 * numpad key. Escape and Backspace come back as is so menus can use them.
 * Null for keys a menu ignores, such as modifiers and dead keys.
 */
export function menuKeyOf(
  event: { key: string; code?: string; shiftKey?: boolean; getModifierState?: (key: "CapsLock") => boolean },
  platform: Platform = "macos",
): string | null {
  if (event.code && NUMPAD.has(event.code)) return event.code;
  const { key } = event;
  if (key === " ") return "Space";
  if (NAMED.has(key) || key === "Escape" || key === "Backspace") return key;
  if ([...key].length !== 1 || !key.trim()) return null;
  // Match native held-leader selection on Windows and X11: Shift picks case.
  if (platform !== "macos" && event.getModifierState?.("CapsLock")) {
    const letter = event.shiftKey ? key.toUpperCase() : key.toLowerCase();
    if ([...letter].length === 1) return letter;
  }
  return key;
}

const NUMPAD_SIGNS: Record<string, string> = {
  NumpadDecimal: ".",
  NumpadAdd: "+",
  NumpadSubtract: "−",
  NumpadMultiply: "×",
  NumpadDivide: "÷",
  NumpadEnter: "Enter",
  NumpadEqual: "=",
};

const MAC_LEGENDS: Record<string, string> = {
  Tab: "⇥",
  Enter: "↩",
  Delete: "⌦",
  Home: "↖",
  End: "↘",
  PageUp: "⇞",
  PageDown: "⇟",
  Escape: "esc",
  Backspace: "⌫",
};

const PC_LEGENDS: Record<string, string> = {
  Insert: "Ins",
  Delete: "Del",
  PageUp: "PgUp",
  PageDown: "PgDn",
  Escape: "Esc",
  Backspace: "⌫",
};

const ARROWS: Record<string, string> = { ArrowUp: "↑", ArrowDown: "↓", ArrowLeft: "←", ArrowRight: "→" };

/** How a menu key is printed beside its item: `a`, `F5`, `PgUp`, `Num 5`, `⇥` on a Mac. */
export function keyText(key: string, platform: Platform): string {
  if (NUMPAD.has(key)) {
    const sign = NUMPAD_SIGNS[key] ?? key.slice("Numpad".length);
    return `Num ${platform === "macos" && key === "NumpadEnter" ? "↩" : sign}`;
  }
  if (ARROWS[key]) return ARROWS[key];
  return (platform === "macos" ? MAC_LEGENDS[key] : PC_LEGENDS[key]) ?? key;
}

/** How a key is engraved on the map: `A`, `1`, `⇧C`, `F5`, `Num 5`. */
export function keyCap(key: string, platform: Platform = "macos"): string {
  if ([...key].length !== 1) return keyText(key, platform);
  if (key.toUpperCase() === key && key.toLowerCase() !== key) return `⇧${key}`;
  return key.toUpperCase();
}

const SPOKEN: Record<string, string> = {
  PageUp: "Page Up",
  PageDown: "Page Down",
  ArrowUp: "Up Arrow",
  ArrowDown: "Down Arrow",
  ArrowLeft: "Left Arrow",
  ArrowRight: "Right Arrow",
  NumpadDecimal: "Numpad .",
  NumpadAdd: "Numpad +",
  NumpadSubtract: "Numpad −",
  NumpadMultiply: "Numpad ×",
  NumpadDivide: "Numpad ÷",
  NumpadEnter: "Numpad Enter",
  NumpadEqual: "Numpad =",
};

/** A key's name for screen readers: `A`, `⇧C`, `F5`, `Page Up`, `Numpad 5`, `Forward Delete` on a Mac. */
export function keySpoken(key: string, platform: Platform = "macos"): string {
  if ([...key].length === 1) return keyCap(key, platform);
  if (SPOKEN[key]) return SPOKEN[key];
  if (/^Numpad\d$/.test(key)) return `Numpad ${key.slice(-1)}`;
  if (key === "Delete" && platform === "macos") return "Forward Delete";
  return key;
}
