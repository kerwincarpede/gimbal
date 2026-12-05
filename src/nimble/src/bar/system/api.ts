import { invoke } from "@tauri-apps/api/core";

export interface SystemMemoryReading {
  usedBytes: number;
  totalBytes: number;
  usedPercent: number;
}

export interface SystemCoreCounts {
  performance: number;
  efficiency: number;
}

export interface SystemMemoryBreakdown {
  appsBytes: number;
  wiredBytes: number;
  compressedBytes: number;
  cachedBytes: number;
}

export type SystemPressure = "normal" | "warning" | "critical";

export interface SystemBusyApp {
  pid: number;
  name: string;
  cpuTenths: number;
}

export interface SystemMemoryApp {
  pid: number;
  name: string;
  bytes: number;
}

export interface SystemSwap {
  usedBytes: number;
  totalBytes: number;
}

export interface SystemDetail {
  coreLoad: (number | null)[];
  coreCounts: SystemCoreCounts | null;
  memory: SystemMemoryBreakdown | null;
  pressure: SystemPressure | null;
  busiestApps: SystemBusyApp[] | null;
  largestApps?: SystemMemoryApp[] | null;
  swap?: SystemSwap | null;
}

export interface SystemReading {
  revision: number;
  cpuPercent: number | null;
  cpuHistory: number[];
  memory: SystemMemoryReading | null;
  memoryHistory?: number[];
  detail: SystemDetail | null;
}

export function systemReadingEvent(label: string): string {
  return `bar://system-reading/${label}`;
}

export function systemReading(): Promise<SystemReading> {
  return invoke("system_reading");
}

export function openActivityMonitor(): Promise<void> {
  return invoke("open_activity_monitor");
}
