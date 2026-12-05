import { invoke } from "@tauri-apps/api/core";

export interface DeviceClock {
  time: string;
  minuteMs: number;
  offsetSeconds: number;
  firstWeekday: number;
}

export type DevicePower =
  | { kind: "discharging" | "charging"; minutes: number | null }
  | { kind: "charged" | "pluggedIn" };

export interface DeviceBattery {
  percent: number;
  power: DevicePower;
}

export interface DeviceAudio {
  outputId: number;
  name: string | null;
  volume: number | null;
  volumeSettable: boolean;
  muted: boolean | null;
  muteSettable: boolean;
}

export interface DeviceDisplayAwake {
  sinceMs: number;
  stopChord: string | null;
}

export interface DeviceReading {
  revision: number;
  clock: DeviceClock | null;
  battery: DeviceBattery | null;
  audio: DeviceAudio | null;
  displayAwake: DeviceDisplayAwake | null;
}

export function deviceReadingEvent(label: string): string {
  return `bar://device-reading/${label}`;
}

export function deviceReading(): Promise<DeviceReading> {
  return invoke("device_reading");
}

export function setVolume(outputId: number, percent: number): Promise<DeviceReading> {
  return invoke("set_volume", { outputId, percent });
}

export function setMuted(outputId: number, muted: boolean): Promise<DeviceReading> {
  return invoke("set_muted", { outputId, muted });
}

export function stopDisplayAwake(): Promise<void> {
  return invoke("set_display_awake", { enabled: false });
}

export interface DeviceOutputChoice {
  id: number;
  name: string;
}

export type DeviceBatteryCondition = "normal" | "serviceRecommended";

export interface DeviceBatteryHealth {
  cycleCount: number | null;
  maxCapacity: number | null;
  condition: DeviceBatteryCondition | null;
  temperature?: number | null;
}

export function audioOutputs(): Promise<DeviceOutputChoice[]> {
  return invoke("audio_outputs");
}

export function setAudioOutput(outputId: number): Promise<void> {
  return invoke("set_audio_output", { outputId });
}

export interface DeviceBatterySample {
  at: number;
  percent: number;
  charging: boolean;
}

export function batteryHistory(): Promise<DeviceBatterySample[]> {
  return invoke("battery_history");
}

export function batteryHealth(): Promise<DeviceBatteryHealth | null> {
  return invoke("battery_health");
}
