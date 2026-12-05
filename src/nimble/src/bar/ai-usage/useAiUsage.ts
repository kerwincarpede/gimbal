import { getCurrentWindow } from "@tauri-apps/api/window";
import { createContext, useEffect, useState } from "react";
import { aiUsage, aiUsageEvent, type AiDisplay, type AiSummary, type AiUsage } from "./api";

/** The ring's summary, so the widget re-renders only when it changes. */
export const AiSummaryContext = createContext<AiSummary | null>(null);

/** What the widget shows: the lowest balance or each provider's. */
export const AiDisplayContext = createContext<AiDisplay>("byProvider");

/** The whole state, consumed only by an open AI usage panel. */
export const AiUsagePanelContext = createContext<AiUsage | null>(null);

/** One subscription for the widget and its panel. Rust pushes; nothing here polls. */
export function useAiUsage() {
  const [usage, setUsage] = useState<AiUsage | null>(null);
  useEffect(() => {
    let disposed = false;
    const update = (next: AiUsage) => {
      if (disposed) return;
      setUsage((current) => {
        if (current && next.revision < current.revision) return current;
        // Providers arrive only while a panel is open. Keeping the last ones
        // lets the panel open on them at once, then update in place.
        return next.providers === null && current?.providers ? { ...next, providers: current.providers } : next;
      });
    };
    // Subscribe before fetching so a change during mount isn't lost.
    const window = getCurrentWindow();
    const subscription = window.listen<AiUsage>(aiUsageEvent(window.label), ({ payload }) => update(payload));
    void subscription.then(() => disposed ? undefined : aiUsage().then(update)).catch(() => {});
    return () => {
      disposed = true;
      void subscription.then((unlisten) => unlisten()).catch(() => {});
    };
  }, []);
  return usage;
}
