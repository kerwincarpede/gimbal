import { isNamedKey } from "./menuKeys";

/** Physical shortcut spelling for a menu key; mirrors `shortcut_key` in model.rs. */
export function hyperShortcutKey(key: string): string | null {
  if (/^[a-z]$/i.test(key)) return `Key${key.toUpperCase()}`;
  if (/^[0-9]$/.test(key)) return `Digit${key}`;
  if (isNamedKey(key)) return key;
  const punctuation: Record<string, string> = {
    ";": "Semicolon", "=": "Equal", ",": "Comma", "-": "Minus",
    ".": "Period", "/": "Slash", "`": "Backquote", "[": "BracketLeft",
    "\\": "Backslash", "]": "BracketRight", "'": "Quote",
  };
  return punctuation[key] ?? null;
}
