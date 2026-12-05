import { invoke } from "@tauri-apps/api/core";

/** Mirrors `Clock` in src-tauri/src/bar/device/reading_types.rs. */
export interface DeviceClock {
  time: string;
  minuteMs: number;
  /** UTC offset at this minute, from the same clock that formats the time. */
  offsetSeconds: number;
  /** Sunday is 0. */
  firstWeekday: number;
}

/** Mirrors `Power` in src-tauri/src/bar/device/reading_types.rs. */
export type DevicePower =
  | { kind: "discharging" | "charging"; minutes: number | null }
  | { kind: "charged" | "pluggedIn" };

/** Mirrors `Battery` in src-tauri/src/bar/device/reading_types.rs. */
export interface DeviceBattery {
  percent: number;
  power: DevicePower;
}

/** Mirrors `Audio` in src-tauri/src/bar/device/reading_types.rs. */
export interface DeviceAudio {
  outputId: number;
  name: string | null;
  volume: number | null;
  volumeSettable: boolean;
  muted: boolean | null;
  muteSettable: boolean;
}

/** Mirrors `DisplayAwake` in src-tauri/src/bar/device/reading_types.rs. */
export interface DeviceDisplayAwake {
  sinceMs: number;
  stopChord: string | null;
}

/** Mirrors `Snapshot` in src-tauri/src/bar/device/reading_types.rs. */
export interface DeviceReading {
  revision: number;
  clock: DeviceClock | null;
  battery: DeviceBattery | null;
  audio: DeviceAudio | null;
  displayAwake: DeviceDisplayAwake | null;
}

/** Each bar gets its own event name so other webviews do not need to wake. */
export function deviceReadingEvent(label: string): string {
  return `bar://device-reading/${label}`;
}

export function deviceReading(): Promise<DeviceReading> {
  return invoke("device_reading");
}

/** Returns the native reading after the write, ordered with pushed readings. */
export function setVolume(outputId: number, percent: number): Promise<DeviceReading> {
  return invoke("set_volume", { outputId, percent });
}

export function setMuted(outputId: number, muted: boolean): Promise<DeviceReading> {
  return invoke("set_muted", { outputId, muted });
}

export function stopDisplayAwake(): Promise<void> {
  return invoke("set_display_awake", { enabled: false });
}

/** Mirrors `OutputChoice` in src-tauri/src/bar/device/reading_types.rs. */
export interface DeviceOutputChoice {
  id: number;
  name: string;
}

/** Mirrors `Condition` in src-tauri/src/bar/device/reading_types.rs. */
export type DeviceBatteryCondition = "normal" | "serviceRecommended";

/** Mirrors `BatteryHealth` in src-tauri/src/bar/device/reading_types.rs. */
export interface DeviceBatteryHealth {
  cycleCount: number | null;
  /** Full charge capacity as a percentage of the design capacity. */
  maxCapacity: number | null;
  condition: DeviceBatteryCondition | null;
  /** Whole degrees Celsius. */
  temperature?: number | null;
}

/** The outputs the Volume panel can switch to. Read when the panel opens. */
export function audioOutputs(): Promise<DeviceOutputChoice[]> {
  return invoke("audio_outputs");
}

/** Makes another output the default; its reading follows as an event. */
export function setAudioOutput(outputId: number): Promise<void> {
  return invoke("set_audio_output", { outputId });
}

/** One kept charge reading. Mirrors `BatterySample` in src-tauri/src/bar/device/history.rs. */
export interface DeviceBatterySample {
  /** Unix seconds. */
  at: number;
  percent: number;
  charging: boolean;
}

/** The last 12 hours of charge, sampled every 30 minutes and kept in memory. */
export function batteryHistory(): Promise<DeviceBatterySample[]> {
  return invoke("battery_history");
}

/** Reads cycle count, capacity and condition when the Battery panel opens. */
export function batteryHealth(): Promise<DeviceBatteryHealth | null> {
  return invoke("battery_health");
}
