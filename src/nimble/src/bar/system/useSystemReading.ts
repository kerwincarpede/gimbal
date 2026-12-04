import { getCurrentWindow } from "@tauri-apps/api/window";
import { useEffect, useState } from "react";
import { SYSTEM_READING_EVENT, systemReading, type SystemReading } from "./api";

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
    const subscription = getCurrentWindow().listen<SystemReading>(SYSTEM_READING_EVENT, ({ payload }) => update(payload));
    void subscription.then(() => disposed ? undefined : systemReading().then(update)).catch(() => {});
    return () => {
      disposed = true;
      void subscription.then((unlisten) => unlisten()).catch(() => {});
    };
  }, []);
  return reading;
}
