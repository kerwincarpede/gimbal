import type { Platform } from "../runtime/types";
import { keyCap, keySpoken } from "./menuKeys";

/** Which part of a full-size keyboard a key sits in. */
export type Zone = "function" | "typing" | "navigation" | "numpad";

/**
 * One physical key on the keyboard map. `x`, `y`, `w` and `h` are in key
 * widths from the top-left corner. `key` is the menu key it stores, or null
 * when menus cannot use it; `reserved` names what a kept key does instead.
 */
export interface Slot {
  code: string;
  key: string | null;
  cap: string;
  name: string;
  x: number;
  y: number;
  w: number;
  h: number;
  zone: Zone;
  reserved?: string;
}

/** The map's size in key widths: the typing block, navigation cluster and numpad. */
export const LAYOUT_SIZE = { width: 22.5, height: 6.5 } as const;

type Spec = [code: string, key: string | null, x: number, w?: number, cap?: string, name?: string, h?: number];

const row = (y: number, zone: Zone, platform: Platform, specs: Spec[]): Slot[] =>
  specs.map(([code, key, x, w = 1, cap, name, h = 1]) => ({
    code,
    key,
    cap: cap ?? (key ? keyCap(key, platform) : code),
    name: name ?? (key ? keySpoken(key, platform) : cap ?? code),
    x,
    y,
    w,
    h,
    zone,
  }));

/** The top-row and letter keys, with the US engravings menus store. */
const chars = (codes: string[], keys: string, x: number): Spec[] => codes.map((code, i) => [code, keys[i], x + i]);

const letters = (keys: string, x: number): Spec[] => chars([...keys].map((ch) => `Key${ch.toUpperCase()}`), keys, x);

/**
 * A full-size US QWERTY keyboard as this platform engraves it: the
 * function row, typing block, navigation cluster, arrows and numpad in their
 * usual places.
 */
export function keyboardLayout(platform: Platform): Slot[] {
  const mac = platform === "macos";
  const meta = { macos: "⌘", windows: "Win", linux: "Super" }[platform];
  const alt = mac ? "⌥" : "Alt";
  const ctrl = mac ? "⌃" : "Ctrl";
  const fn = (n: number, x: number): Spec => [`F${n}`, `F${n}`, x];
  const slots = [
    ...row(0, "function", platform, [
      ["Escape", "Escape", 0],
      ...[1, 2, 3, 4].map((n, i) => fn(n, 2 + i)),
      ...[5, 6, 7, 8].map((n, i) => fn(n, 6.5 + i)),
      ...[9, 10, 11, 12].map((n, i) => fn(n, 11 + i)),
    ]),
    ...row(
      0,
      "navigation",
      platform,
      mac
        ? [fn(13, 15.25), fn(14, 16.25), fn(15, 17.25)]
        : [["PrintScreen", null, 15.25, 1, "PrtSc", "Print Screen"], ["ScrollLock", null, 16.25, 1, "ScrLk", "Scroll Lock"], ["Pause", null, 17.25, 1, "Pause"]],
    ),
    ...row(1.5, "typing", platform, [
      ...chars(["Backquote", "Digit1", "Digit2", "Digit3", "Digit4", "Digit5", "Digit6", "Digit7", "Digit8", "Digit9", "Digit0", "Minus", "Equal"], "`1234567890-=", 0),
      ["Backspace", "Backspace", 13, 2],
    ]),
    ...row(2.5, "typing", platform, [
      ["Tab", "Tab", 0, 1.5],
      ...letters("qwertyuiop", 1.5),
      ...chars(["BracketLeft", "BracketRight", "Backslash"], "[]\\", 11.5),
    ]),
    ...row(3.5, "typing", platform, [
      ["CapsLock", null, 0, 1.75, mac ? "⇪" : "Caps", "Caps Lock"],
      ...letters("asdfghjkl", 1.75),
      ...chars(["Semicolon", "Quote"], ";'", 10.75),
      ["Enter", "Enter", 12.75, 2.25],
    ]),
    ...row(4.5, "typing", platform, [
      ["ShiftLeft", null, 0, 2.25, mac ? "⇧" : "Shift", "Shift"],
      ...letters("zxcvbnm", 2.25),
      ...chars(["Comma", "Period", "Slash"], ",./", 9.25),
      ["ShiftRight", null, 12.25, 2.75, mac ? "⇧" : "Shift", "Right Shift"],
    ]),
    ...row(
      5.5,
      "typing",
      platform,
      mac
        ? [
            ["ControlLeft", null, 0, 1.25, ctrl, "Control"],
            ["AltLeft", null, 1.25, 1.25, alt, "Option"],
            ["MetaLeft", null, 2.5, 1.25, meta, "Command"],
            ["Space", "Space", 3.75, 6.25],
            ["MetaRight", null, 10, 1.25, meta, "Right Command"],
            ["AltRight", null, 11.25, 1.25, alt, "Right Option"],
            ["ControlRight", null, 12.5, 1.25, ctrl, "Right Control"],
          ]
        : [
            ["ControlLeft", null, 0, 1.25, ctrl, "Control"],
            ["MetaLeft", null, 1.25, 1.25, meta, meta === "Win" ? "Windows" : "Super"],
            ["AltLeft", null, 2.5, 1.25, alt, "Alt"],
            ["Space", "Space", 3.75, 6.25],
            ["AltRight", null, 10, 1.25, alt, "Right Alt"],
            ["MetaRight", null, 11.25, 1.25, meta, meta === "Win" ? "Right Windows" : "Right Super"],
            ["ContextMenu", null, 12.5, 1.25, "Menu", "Menu"],
            ["ControlRight", null, 13.75, 1.25, ctrl, "Right Control"],
          ],
    ),
    ...row(1.5, "navigation", platform, [
      mac ? ["Fn", null, 15.25, 1, "fn", "Fn"] : ["Insert", "Insert", 15.25],
      ["Home", "Home", 16.25],
      ["PageUp", "PageUp", 17.25],
    ]),
    ...row(2.5, "navigation", platform, [["Delete", "Delete", 15.25], ["End", "End", 16.25], ["PageDown", "PageDown", 17.25]]),
    ...row(4.5, "navigation", platform, [["ArrowUp", "ArrowUp", 16.25]]),
    ...row(5.5, "navigation", platform, [["ArrowLeft", "ArrowLeft", 15.25], ["ArrowDown", "ArrowDown", 16.25], ["ArrowRight", "ArrowRight", 17.25]]),
    ...numpad(platform),
  ];
  return slots.map((slot) =>
    slot.key === "Escape" ? { ...slot, key: null, reserved: "Close" } : slot.key === "Backspace" ? { ...slot, key: null, reserved: "Back" } : slot,
  );
}

/**
 * The numpad. A PC's has Num Lock / * - across the top and a two-high +;
 * a full-size Apple keyboard's has clear = / * across the top, − beside
 * 7 8 9, a one-high + beside 4 5 6, and F16–F19 above it.
 */
function numpad(platform: Platform): Slot[] {
  const num = (code: string, x: number, cap: string, w = 1, h = 1): Spec => [code, code, x, w, cap, undefined, h];
  const digits = (y: number, from: number): Slot[] =>
    row(y, "numpad", platform, [0, 1, 2].map((i) => num(`Numpad${from + i}`, 18.5 + i, String(from + i))));
  const bottom = [
    ...digits(3.5, 4),
    ...digits(4.5, 1),
    ...row(5.5, "numpad", platform, [num("Numpad0", 18.5, "0", 2), num("NumpadDecimal", 20.5, ".")]),
  ];
  if (platform === "macos") {
    return [
      ...row(0, "numpad", platform, [16, 17, 18, 19].map((n, i): Spec => [`F${n}`, `F${n}`, 18.5 + i])),
      ...row(1.5, "numpad", platform, [
        ["NumLock", null, 18.5, 1, "clear", "Clear"],
        num("NumpadEqual", 19.5, "="),
        num("NumpadDivide", 20.5, "/"),
        num("NumpadMultiply", 21.5, "*"),
      ]),
      ...digits(2.5, 7),
      ...row(2.5, "numpad", platform, [num("NumpadSubtract", 21.5, "−")]),
      ...row(3.5, "numpad", platform, [num("NumpadAdd", 21.5, "+")]),
      ...row(4.5, "numpad", platform, [num("NumpadEnter", 21.5, "↩", 1, 2)]),
      ...bottom,
    ];
  }
  return [
    ...row(1.5, "numpad", platform, [
      ["NumLock", null, 18.5, 1, "Num", "Num Lock"],
      num("NumpadDivide", 19.5, "÷"),
      num("NumpadMultiply", 20.5, "×"),
      num("NumpadSubtract", 21.5, "−"),
    ]),
    ...digits(2.5, 7),
    ...row(2.5, "numpad", platform, [num("NumpadAdd", 21.5, "+", 1, 2)]),
    ...row(4.5, "numpad", platform, [num("NumpadEnter", 21.5, "Enter", 1, 2)]),
    ...bottom,
  ];
}

/** The physical key a leader trigger ends on, as `KeyboardEvent.code` names it. */
export function triggerCode(trigger: string): string {
  const main = trigger.split("+").filter(Boolean).pop() ?? "";
  if (/^[A-Za-z]$/.test(main)) return `Key${main.toUpperCase()}`;
  if (/^[0-9]$/.test(main)) return `Digit${main}`;
  return main;
}
