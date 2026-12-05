import { invoke } from "@tauri-apps/api/core";

export type AiTone = "ok" | "warn" | "bad";

export interface AiSummary {
  percent: number | null;
  tone: AiTone;
  stale: boolean;
  ageMinutes: number | null;
  provider: string | null;
  limit: string | null;
  balances: AiBalance[];
}

export interface AiBalance {
  id: string;
  name: string;
  percent: number | null;
  tone: AiTone;
  stale: boolean;
  ageMinutes: number | null;
  limit: string | null;
}

export type AiDisplay = "lowest" | "byProvider";

export type AiProviderId = "claude" | "codex" | "copilot" | "antigravity";

export interface AiLimit {
  name: string;
  group: string | null;
  remaining: number;
  tone: AiTone;
  resetsAt: number | null;
  resetsInMinutes: number | null;
  pace: number | null;
  behind: number | null;
}

export interface AiWarning {
  limit: string;
  behind: number;
  runsOutAt: number | null;
}

export interface AiProvider {
  id: string;
  name: string;
  detail: string | null;
  status: "fresh" | "stale" | "none";
  ageMinutes: number | null;
  message: string | null;
  limits: AiLimit[];
  warning: AiWarning | null;
  resets?: number | null;
  retryAt?: number | null;
}

export interface AiRefresh {
  configured: boolean;
  running: boolean;
}

export interface AiUsage {
  revision: number;
  summary: AiSummary;
  providers: AiProvider[] | null;
  refresh: AiRefresh;
  display: AiDisplay;
}

export function aiUsageEvent(label: string): string {
  return `bar://ai-usage/${label}`;
}

export function aiUsage(): Promise<AiUsage> {
  return invoke("ai_usage");
}

export function aiUsageRefresh(): Promise<void> {
  return invoke("ai_usage_refresh");
}
