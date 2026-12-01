import { useState } from "react";
import type { MenuItem } from "./types";

/** The key last copied or cut, kept while Nimble runs so it can be pasted into another menu or leader. */
let copied: MenuItem | null = null;

/** Leader Cuts' own clipboard for keys: what was copied last, and a way to replace it. */
export function useKeyClipboard(): [MenuItem | null, (item: MenuItem | null) => void] {
  const [item, setItem] = useState<MenuItem | null>(() => copied);
  return [
    item,
    (next) => {
      copied = next;
      setItem(next);
    },
  ];
}

/** Whether a key press at `target` belongs to text the user is editing or a dialogue, not to the keyboard map. */
export function typingAt(target: EventTarget | null): boolean {
  const element = target instanceof Element ? target : null;
  return !!element?.closest("input, textarea, select, [contenteditable=''], [contenteditable='true'], .dlg, .kc.lg, .kc.xl");
}

/** The clipboard command a key press asks for, using ⌘ on macOS and Ctrl elsewhere, or null. */
export function clipboardCommand(event: Pick<KeyboardEvent, "key" | "metaKey" | "ctrlKey" | "altKey" | "shiftKey">, mac: boolean): "copy" | "cut" | "paste" | null {
  const modifier = mac ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey;
  if (!modifier || event.altKey || event.shiftKey) return null;
  switch (event.key.toLowerCase()) {
    case "c":
      return "copy";
    case "x":
      return "cut";
    case "v":
      return "paste";
    default:
      return null;
  }
}
