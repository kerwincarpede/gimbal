import { getCurrentWindow } from "@tauri-apps/api/window";
import { createContext, useContext, useEffect, useState } from "react";
import type { VolumeWrites } from "./volumeWrites";
import { deviceReading, deviceReadingEvent, type DeviceReading } from "./api";

export const DeviceReadingContext = createContext<DeviceReading | null>(null);
export const VolumeWritesContext = createContext<VolumeWrites | null>(null);

export function useDeviceReading() {
  return useContext(DeviceReadingContext);
}

/** One subscription per webview, shared by its widgets and open Device panel. */
export function useDeviceSubscription(volumeWrites: VolumeWrites) {
  const [reading, setReading] = useState<DeviceReading | null>(null);
  useEffect(() => {
    let disposed = false;
    const update = (sample: DeviceReading) => {
      if (!disposed) {
        volumeWrites.observe(sample);
        setReading((current) => !current || sample.revision > current.revision ? sample : current);
      }
    };
    // Subscribe first, then fetch. Revisions keep a slow initial reply from winning.
    const window = getCurrentWindow();
    const subscription = window.listen<DeviceReading>(deviceReadingEvent(window.label), ({ payload }) => update(payload));
    void subscription.then(() => disposed ? undefined : deviceReading().then(update)).catch(() => {});
    return () => {
      disposed = true;
      void subscription.then((unlisten) => unlisten()).catch(() => {});
    };
  }, [volumeWrites]);
  return reading;
}
