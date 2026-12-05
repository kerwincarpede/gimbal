import { getCurrentWindow } from "@tauri-apps/api/window";
import { createContext, useContext, useEffect, useSyncExternalStore } from "react";
import type { DeviceReadings } from "./deviceReadings";
import { deviceReading, deviceReadingEvent, type DeviceReading } from "./api";

export const DeviceReadingsContext = createContext<DeviceReadings | null>(null);

export function useDeviceReadings() {
  const readings = useContext(DeviceReadingsContext);
  if (!readings) throw new Error("The Device controls need the bar's device readings.");
  return readings;
}

export function useDeviceReading() {
  const readings = useDeviceReadings();
  return useSyncExternalStore(readings.subscribe, readings.current);
}

export function useDeviceSubscription(readings: DeviceReadings) {
  useEffect(() => {
    let disposed = false;
    const update = (sample: DeviceReading) => {
      if (!disposed) readings.observe(sample);
    };
    const window = getCurrentWindow();
    const subscription = window.listen<DeviceReading>(deviceReadingEvent(window.label), ({ payload }) => update(payload));
    void subscription.then(() => disposed ? undefined : deviceReading().then(update)).catch(() => {});
    return () => {
      disposed = true;
      void subscription.then((unlisten) => unlisten()).catch(() => {});
    };
  }, [readings]);
}
