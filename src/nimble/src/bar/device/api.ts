import { invoke } from "@tauri-apps/api/core";

/** Mirrors `Clock` in src-tauri/src/bar/device/reading_types.rs. */
export interface DeviceClock {
  time: string;
  minuteMs: number;
  /** Sunday is 0. */
  firstWeekday: number;
}

/** Mirrors `Power` in src-tauri/src/bar/device/reading_types.rs. */
export type DevicePower =
  | { kind: "discharging" | "charging"; minutes: number | null }
  | { kind: "charged" | "onPower" };

/** Mirrors `Battery` in src-tauri/src/bar/device/reading_types.rs. */
export interface DeviceBattery {
  percent: number;
  power: DevicePower;
}

/** Mirrors `Audio` in src-tauri/src/bar/device/reading_types.rs. */
export interface DeviceAudio {
  name: string | null;
  volume: number | null;
  volumeSettable: boolean;
  muted: boolean | null;
  muteSettable: boolean;
}

/** Mirrors `Snapshot` in src-tauri/src/bar/device/reading_types.rs. */
export interface DeviceReading {
  revision: number;
  clock: DeviceClock | null;
  battery: DeviceBattery | null;
  audio: DeviceAudio | null;
}

/** Each bar gets its own event name so other webviews do not need to wake. */
export function deviceReadingEvent(label: string): string {
  return `bar://device-reading/${label}`;
}

export function deviceReading(): Promise<DeviceReading> {
  return invoke("device_reading");
}

export function setVolume(percent: number): Promise<void> {
  return invoke("set_volume", { percent });
}

export function setMuted(muted: boolean): Promise<void> {
  return invoke("set_muted", { muted });
}
