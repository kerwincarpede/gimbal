import { invoke } from "@tauri-apps/api/core";

/** Mirrors `MemoryReading` in src-tauri/src/bar/system/mod.rs. */
export interface SystemMemoryReading {
  usedBytes: number;
  totalBytes: number;
  usedPercent: number;
}

/** Mirrors `CoreCounts` in src-tauri/src/bar/system/mod.rs. */
export interface SystemCoreCounts {
  performance: number;
  efficiency: number;
}

/** Mirrors `MemoryBreakdown` in src-tauri/src/bar/system/mod.rs. */
export interface SystemMemoryBreakdown {
  appsBytes: number;
  wiredBytes: number;
  compressedBytes: number;
  cachedBytes: number;
}

/** Mirrors `Pressure` in src-tauri/src/bar/system/mod.rs. */
export type SystemPressure = "normal" | "warning" | "critical";

/** Mirrors `BusyApp` in src-tauri/src/bar/system/mod.rs. */
export interface SystemBusyApp {
  pid: number;
  name: string;
  cpuTenths: number;
}

/** Mirrors `MemoryApp` in src-tauri/src/bar/system/mod.rs. */
export interface SystemMemoryApp {
  pid: number;
  name: string;
  bytes: number;
}

/** Mirrors `Swap` in src-tauri/src/bar/system/mod.rs. */
export interface SystemSwap {
  usedBytes: number;
  totalBytes: number;
}

/** Mirrors `Detail` in src-tauri/src/bar/system/mod.rs. */
export interface SystemDetail {
  coreLoad: (number | null)[];
  coreCounts: SystemCoreCounts | null;
  memory: SystemMemoryBreakdown | null;
  pressure: SystemPressure | null;
  busiestApps: SystemBusyApp[] | null;
  largestApps?: SystemMemoryApp[] | null;
  swap?: SystemSwap | null;
}

/** Mirrors `Reading` in src-tauri/src/bar/system/mod.rs. */
export interface SystemReading {
  revision: number;
  cpuPercent: number | null;
  cpuHistory: number[];
  memory: SystemMemoryReading | null;
  /** Memory in use as a percentage of installed memory, oldest first. */
  memoryHistory?: number[];
  detail: SystemDetail | null;
}

/** The reading event for a single bar webview, including its System panel. */
export function systemReadingEvent(label: string): string {
  return `bar://system-reading/${label}`;
}

/** Returns the shared sample and CPU history without starting a read. */
export function systemReading(): Promise<SystemReading> {
  return invoke("system_reading");
}

/** Opens the macOS app from the System panel. */
export function openActivityMonitor(): Promise<void> {
  return invoke("open_activity_monitor");
}
