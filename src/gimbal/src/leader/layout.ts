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

/** The full-size map's size in key widths: the typing block, navigation cluster and numpad. */
export const LAYOUT_SIZE = { width: 22.5, height: 6.5 } as const;

/** A keyboard the map can show. Stored on this computer, so the ids never change. */
export type Keyboard = "macbook" | "magic" | "magic-numpad" | "laptop" | "tenkeyless" | "full";

/** A keyboard offered on a platform, with what sets it apart. */
export interface KeyboardChoice {
  id: Keyboard;
  name: string;
  /** A shorter name for the picker's button, when the full one would crowd the map's header. */
  short?: string;
  about: string;
}

/** The keyboards each platform offers, smallest first. The last is full size, the default. */
export const KEYBOARDS: Record<Platform, KeyboardChoice[]> = {
  macos: [
    { id: "macbook", name: "MacBook keyboard", about: "Built in, with Touch ID" },
    { id: "magic", name: "Magic Keyboard", about: "Function row, arrows and navigation keys" },
    { id: "magic-numpad", name: "Magic Keyboard with Numeric Keypad", short: "Magic Keyboard + Keypad", about: "F1 to F19, navigation keys and keypad" },
  ],
  windows: [
    { id: "laptop", name: "Laptop", about: "Function row and arrows" },
    { id: "tenkeyless", name: "Tenkeyless", about: "Function row, arrows and navigation keys" },
    { id: "full", name: "Full size", about: "Navigation keys and numpad" },
  ],
  linux: [
    { id: "laptop", name: "Laptop", about: "Function row and arrows" },
    { id: "tenkeyless", name: "Tenkeyless", about: "Function row, arrows and navigation keys" },
    { id: "full", name: "Full size", about: "Navigation keys and numpad" },
  ],
};

/** The full-size keyboard, which the map shows until someone picks another. */
export function defaultKeyboard(platform: Platform): Keyboard {
  return KEYBOARDS[platform][KEYBOARDS[platform].length - 1].id;
}

/** The stored keyboard when this platform offers it, or the default. */
export function keyboardFor(platform: Platform, stored: string | null): Keyboard {
  return KEYBOARDS[platform].find(({ id }) => id === stored)?.id ?? defaultKeyboard(platform);
}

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

const fn = (n: number, x: number, h = 1): Spec => [`F${n}`, `F${n}`, x, 1, undefined, undefined, h];

/** The engravings of the modifier keys on this platform. */
function modifiers(platform: Platform) {
  const mac = platform === "macos";
  const meta = { macos: "⌘", windows: "Win", linux: "Super" }[platform];
  return {
    mac,
    meta,
    metaName: meta === "Win" ? "Windows" : "Super",
    alt: mac ? "⌥" : "Alt",
    ctrl: mac ? "⌃" : "Ctrl",
  };
}

/** The number row to the Shift row, fifteen keys wide, with the number row at `top`. */
function typingRows(platform: Platform, top: number): Slot[] {
  const { mac } = modifiers(platform);
  return [
    ...row(top, "typing", platform, [
      ...chars(["Backquote", "Digit1", "Digit2", "Digit3", "Digit4", "Digit5", "Digit6", "Digit7", "Digit8", "Digit9", "Digit0", "Minus", "Equal"], "`1234567890-=", 0),
      ["Backspace", "Backspace", 13, 2],
    ]),
    ...row(top + 1, "typing", platform, [
      ["Tab", "Tab", 0, 1.5],
      ...letters("qwertyuiop", 1.5),
      ...chars(["BracketLeft", "BracketRight", "Backslash"], "[]\\", 11.5),
    ]),
    ...row(top + 2, "typing", platform, [
      ["CapsLock", null, 0, 1.75, mac ? "⇪" : "Caps", "Caps Lock"],
      ...letters("asdfghjkl", 1.75),
      ...chars(["Semicolon", "Quote"], ";'", 10.75),
      ["Enter", "Enter", 12.75, 2.25],
    ]),
    ...row(top + 3, "typing", platform, [
      ["ShiftLeft", null, 0, 2.25, mac ? "⇧" : "Shift", "Shift"],
      ...letters("zxcvbnm", 2.25),
      ...chars(["Comma", "Period", "Slash"], ",./", 9.25),
      ["ShiftRight", null, 12.25, 2.75, mac ? "⇧" : "Shift", "Right Shift"],
    ]),
  ];
}

/** Escape and Backspace are kept in every menu, so the map shows them striped. */
function keep(slots: Slot[]): Slot[] {
  return slots.map((slot) =>
    slot.key === "Escape" ? { ...slot, key: null, reserved: "Close" } : slot.key === "Backspace" ? { ...slot, key: null, reserved: "Back" } : slot,
  );
}

/**
 * A full-size US QWERTY keyboard as this platform engraves it: the
 * function row, typing block, navigation cluster, arrows and numpad in their
 * usual places.
 */
export function keyboardLayout(platform: Platform): Slot[] {
  return keep([...deskBoard(platform), ...numpad(platform)]);
}

/** A keyboard's keys and its size in key widths. */
export interface Board {
  slots: Slot[];
  width: number;
  height: number;
}

/** The keys of a keyboard this platform offers, falling back to full size for one it doesn't. */
export function keyboardBoard(platform: Platform, keyboard: Keyboard): Board {
  switch (keyboardFor(platform, keyboard)) {
    case "macbook":
    case "laptop":
      return { slots: keep(laptopBoard(platform)), width: 15, height: LAPTOP_HEIGHT };
    case "magic":
    case "tenkeyless":
      return { slots: keep(deskBoard(platform)), width: 18.25, height: LAYOUT_SIZE.height };
    default:
      return { slots: keyboardLayout(platform), ...LAYOUT_SIZE };
  }
}

/** A laptop's function row is shorter than its other keys. */
const LAPTOP_FN = 0.7;
const LAPTOP_TOP = 0.95;
const LAPTOP_HEIGHT = LAPTOP_TOP + 5;

/**
 * A laptop keyboard fifteen keys wide: a short function row, the typing
 * block, and half-height arrows tucked beside a short bottom row. A MacBook
 * has Touch ID at the end of its function row; a PC laptop has Insert and
 * Delete there and no navigation cluster.
 */
function laptopBoard(platform: Platform): Slot[] {
  const { mac, meta, metaName, alt, ctrl } = modifiers(platform);
  const y = LAPTOP_TOP + 4;
  const half = 0.5;
  const arrows: Spec[] = [
    ["ArrowLeft", "ArrowLeft", 12, 1, undefined, undefined, half],
    ["ArrowDown", "ArrowDown", 13, 1, undefined, undefined, half],
    ["ArrowRight", "ArrowRight", 14, 1, undefined, undefined, half],
  ];
  return [
    ...row(0, "function", platform, mac
      ? [
          ["Escape", "Escape", 0, 1.5, undefined, undefined, LAPTOP_FN],
          ...Array.from({ length: 12 }, (_, i) => fn(i + 1, 1.5 + i, LAPTOP_FN)),
          ["TouchID", null, 13.5, 1.5, "Touch ID", "Touch ID", LAPTOP_FN],
        ]
      : [
          ["Escape", "Escape", 0, 1, undefined, undefined, LAPTOP_FN],
          ...Array.from({ length: 12 }, (_, i) => fn(i + 1, 1 + i, LAPTOP_FN)),
          ["Insert", "Insert", 13, 1, undefined, undefined, LAPTOP_FN],
          ["Delete", "Delete", 14, 1, undefined, undefined, LAPTOP_FN],
        ]),
    ...typingRows(platform, LAPTOP_TOP),
    ...row(y, "typing", platform, mac
      ? [
          ["Fn", null, 0, 1, "fn", "Fn"],
          ["ControlLeft", null, 1, 1, ctrl, "Control"],
          ["AltLeft", null, 2, 1, alt, "Option"],
          ["MetaLeft", null, 3, 1.25, meta, "Command"],
          ["Space", "Space", 4.25, 5.25],
          ["MetaRight", null, 9.5, 1.25, meta, "Right Command"],
          ["AltRight", null, 10.75, 1, alt, "Right Option"],
        ]
      : [
          ["ControlLeft", null, 0, 1, ctrl, "Control"],
          ["Fn", null, 1, 1, "Fn", "Fn"],
          ["MetaLeft", null, 2, 1, meta, metaName],
          ["AltLeft", null, 3, 1, alt, "Alt"],
          ["Space", "Space", 4, 5.5],
          ["AltRight", null, 9.5, 1, alt, "Right Alt"],
          ["ControlRight", null, 10.5, 1.25, ctrl, "Right Control"],
        ]),
    ...row(y, "navigation", platform, [["ArrowUp", "ArrowUp", 13, 1, undefined, undefined, half]]),
    ...row(y + half, "navigation", platform, arrows),
  ];
}

/**
 * A desk keyboard without its numpad: the function row, the typing block,
 * the navigation cluster and the arrows. A Mac's has F13–F15 over its
 * navigation keys and `fn` in place of Insert.
 */
function deskBoard(platform: Platform): Slot[] {
  const { mac, meta, metaName, alt, ctrl } = modifiers(platform);
  return [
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
    ...typingRows(platform, 1.5),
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
            ["MetaLeft", null, 1.25, 1.25, meta, metaName],
            ["AltLeft", null, 2.5, 1.25, alt, "Alt"],
            ["Space", "Space", 3.75, 6.25],
            ["AltRight", null, 10, 1.25, alt, "Right Alt"],
            ["MetaRight", null, 11.25, 1.25, meta, `Right ${metaName}`],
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
  ];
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
