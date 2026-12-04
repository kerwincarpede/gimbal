import { getCurrentWindow } from "@tauri-apps/api/window";
import { createContext, useEffect, useState } from "react";
import { systemReading, systemReadingEvent, type SystemReading } from "./api";

/** The full reading, consumed only by an open System panel. */
export const SystemPanelReading = createContext<SystemReading | null>(null);

/** A single subscription for both system widgets and their detail panel. */
export function useSystemReading() {
  const [reading, setReading] = useState<SystemReading | null>(null);
  useEffect(() => {
    let disposed = false;
    const update = (sample: SystemReading) => {
      if (!disposed) {
        setReading((current) => !current || sample.revision > current.revision ? sample : current);
      }
    };
    // Subscribe before fetching so a sample taken during mount isn't lost.
    const window = getCurrentWindow();
    const subscription = window.listen<SystemReading>(systemReadingEvent(window.label), ({ payload }) => update(payload));
    void subscription.then(() => disposed ? undefined : systemReading().then(update)).catch(() => {});
    return () => {
      disposed = true;
      void subscription.then((unlisten) => unlisten()).catch(() => {});
    };
  }, []);
  return reading;
}
