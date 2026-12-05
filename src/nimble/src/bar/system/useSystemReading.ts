import { getCurrentWindow } from "@tauri-apps/api/window";
import { createContext, useEffect, useState } from "react";
import { systemReading, systemReadingEvent, type SystemReading } from "./api";

export const SystemPanelReading = createContext<SystemReading | null>(null);

export function useSystemReading() {
  const [reading, setReading] = useState<SystemReading | null>(null);
  useEffect(() => {
    let disposed = false;
    const update = (sample: SystemReading) => {
      if (!disposed) {
        setReading((current) => !current || sample.revision > current.revision ? sample : current);
      }
    };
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
