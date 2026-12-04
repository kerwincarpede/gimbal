import { invoke } from "@tauri-apps/api/core";

/** Mirrors `MemoryReading` in src-tauri/src/bar/system/mod.rs. */
export interface SystemMemoryReading {
  usedBytes: number;
  totalBytes: number;
  usedPercent: number;
}

/** Mirrors `Reading` in src-tauri/src/bar/system/mod.rs. */
export interface SystemReading {
  revision: number;
  cpuPercent: number | null;
  cpuHistory: number[];
  memory: SystemMemoryReading | null;
}

/** The reading event for a single bar webview. */
export function systemReadingEvent(label: string): string {
  return `bar://system-reading/${label}`;
}

/** Returns the shared sample and CPU history without starting a read. */
export function systemReading(): Promise<SystemReading> {
  return invoke("system_reading");
}
