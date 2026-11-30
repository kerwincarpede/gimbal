import type { Platform } from "../runtime/types";

const MODIFIERS: Record<Platform, { control: string; alt: string; shift: string; meta: string; join: string }> = {
  macos: { control: "⌃", alt: "⌥", shift: "⇧", meta: "⌘", join: "" },
  windows: { control: "Ctrl", alt: "Alt", shift: "Shift", meta: "Win", join: "+" },
  linux: { control: "Ctrl", alt: "Alt", shift: "Shift", meta: "Super", join: "+" },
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
};

/** One physical key as it is engraved on this platform's keyboard. */
export function keyName(code: string, platform: Platform): string {
  if (code === "MetaRight") return { macos: "Right ⌘", windows: "Right Win", linux: "Right Super" }[platform];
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
  return code;
}

/** A recorded key or shortcut, such as `Control+Alt+Space`, as this platform writes it. */
export function keyLabel(key: string, platform: Platform): string {
  if (!key) return "No key";
  const parts = key.split("+").filter(Boolean);
  const main = parts.pop() ?? "";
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
