import { useState } from "react";
import type { MenuItem } from "./types";

let copied: MenuItem | null = null;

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

export function typingAt(target: EventTarget | null): boolean {
  const element = target instanceof Element ? target : null;
  return !!element?.closest("input, textarea, select, [contenteditable=''], [contenteditable='true'], .dlg, .kc.lg, .kc.xl");
}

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
