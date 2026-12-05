import { useCallback, useSyncExternalStore } from "react";
import { saveSetting, setting, subscribeSettings } from "../runtime/settingStore";
import { normalise, type HighlightSettings } from "./highlight";

let lastRaw: unknown = Symbol("unread");
let lastValue: HighlightSettings = normalise(undefined);

function stored(): HighlightSettings {
  const raw = setting("highlight");
  if (raw !== lastRaw) {
    lastRaw = raw;
    lastValue = normalise(raw);
  }
  return lastValue;
}

export function useHighlight(): [HighlightSettings, (next: HighlightSettings) => Promise<void>] {
  const settings = useSyncExternalStore(subscribeSettings, stored);
  const save = useCallback((next: HighlightSettings) => saveSetting("highlight", next), []);
  return [settings, save];
}
