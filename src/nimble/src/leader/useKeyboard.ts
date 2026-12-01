import { useSyncExternalStore } from "react";
import { saveSetting, setting, subscribeSettings } from "../runtime/settingStore";
import type { Platform } from "../runtime/types";
import { keyboardFor, type Keyboard } from "./layout";

function stored(): string | null {
  const value = setting("keyboard");
  return typeof value === "string" ? value : null;
}

/** One keyboard preference shared by leaders and Hyper shortcuts, kept as this computer's own in computers.toml. Full size until someone picks another. */
export function useKeyboard(platform: Platform): [Keyboard, (keyboard: Keyboard) => void] {
  const keyboard = useSyncExternalStore(subscribeSettings, stored);
  return [keyboardFor(platform, keyboard), (next: Keyboard) => void saveSetting("keyboard", next, true).catch(() => {})];
}
