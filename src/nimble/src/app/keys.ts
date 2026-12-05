import type { Platform } from "../runtime/types";

const MODIFIERS: Record<Platform, { control: string; alt: string; shift: string; meta: string; hyper: string; join: string }> = {
  macos: { control: "⌃", alt: "⌥", shift: "⇧", meta: "⌘", hyper: "✦", join: "" },
  windows: { control: "Ctrl", alt: "Alt", shift: "Shift", meta: "Win", hyper: "Hyper", join: "+" },
  linux: { control: "Ctrl", alt: "Alt", shift: "Shift", meta: "Super", hyper: "Hyper", join: "+" },
};

const ALIASES: Record<string, keyof (typeof MODIFIERS)["macos"]> = {
  control: "control",
  ctrl: "control",
  alt: "alt",
  option: "alt",
  shift: "shift",
  super: "meta",
  meta: "meta",
  cmd: "meta",
  command: "meta",
  hyper: "hyper",
};

/** The shortcut spelling Hyper stands for all four modifiers. */
export const HYPER_PARTS = ["Control", "Alt", "Shift", "Super"] as const;

/** One physical key as it is engraved on this platform's keyboard. */
export function keyName(code: string, platform: Platform): string {
  const sided = /^(Meta|Alt|Control|Shift)(Left|Right)$/.exec(code);
  if (sided) {
    const modifier = sided[1].toLowerCase() as "meta" | "alt" | "control" | "shift";
    return `${sided[2]} ${MODIFIERS[platform][modifier]}`;
  }
  if (code === "ContextMenu") return "Menu";
  if (code === "ScrollLock") return "Scroll Lock";
  if (code === "CapsLock") return platform === "macos" ? "⇪ Caps Lock" : "Caps Lock";
  const letter = /^Key([A-Z])$/.exec(code);
  if (letter) return letter[1];
  const digit = /^Digit([0-9])$/.exec(code);
  if (digit) return digit[1];
  if (code === "Comma") return ",";
  if (code === "Period") return ".";
  if (code === "Slash") return "/";
  if (code === "Semicolon") return ";";
  if (code === "Quote") return "'";
  if (code === "Minus") return "-";
  if (code === "Equal") return "=";
  if (code === "BracketLeft") return "[";
  if (code === "BracketRight") return "]";
  if (code === "Backquote") return "`";
  return code;
}

/** A recorded key or shortcut, such as `Control+Alt+Space`, as this platform writes it. */
export function keyLabel(key: string, platform: Platform): string {
  if (!key) return "No key";
  const all = key.split("+").filter(Boolean);
  const main = all.pop() ?? "";
  // On a Mac, where Caps Lock can send Hyper, all four modifiers read as
  // Hyper however they were spelled. Elsewhere Hyper is spelled out.
  const lower: string[] = all.map((part) => ALIASES[part.toLowerCase()] ?? part);
  const four = lower.length === 4 && ["control", "alt", "shift", "meta"].every((mod) => lower.includes(mod));
  const parts = platform === "macos"
    ? (four ? ["hyper"] : all)
    : all.flatMap((part) => (part.toLowerCase() === "hyper" ? [...HYPER_PARTS] : [part]));
  const names = MODIFIERS[platform];
  const mods = parts.map((part) => {
    const alias = ALIASES[part.toLowerCase()];
    return alias ? names[alias] : part;
  });
  return [...mods, keyName(main, platform)].join(mods.length ? names.join : "");
}

/** The Settings shortcut as this platform writes it. */
export function settingsShortcut(platform: Platform): string {
  return platform === "macos" ? "⌘ ," : "Ctrl ,";
}
