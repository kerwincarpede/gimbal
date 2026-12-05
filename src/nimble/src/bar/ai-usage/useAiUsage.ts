import { getCurrentWindow } from "@tauri-apps/api/window";
import { createContext, useEffect, useState } from "react";
import { aiUsage, aiUsageEvent, type AiDisplay, type AiSummary, type AiUsage } from "./api";

export const AiSummaryContext = createContext<AiSummary | null>(null);

export const AiDisplayContext = createContext<AiDisplay>("byProvider");

export const AiUsagePanelContext = createContext<AiUsage | null>(null);

export function useAiUsage() {
  const [usage, setUsage] = useState<AiUsage | null>(null);
  useEffect(() => {
    let disposed = false;
    const update = (next: AiUsage) => {
      if (disposed) return;
      setUsage((current) => {
        if (current && next.revision < current.revision) return current;
        return next.providers === null && current?.providers ? { ...next, providers: current.providers } : next;
      });
    };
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
