import { invoke } from "@tauri-apps/api/core";

/** Mirrors `Tone` in src-tauri/src/bar/ai_usage/view.rs. */
export type AiTone = "ok" | "warn" | "bad";

/** Mirrors `Summary` in src-tauri/src/bar/ai_usage/view.rs. `percent` is null when nothing has a reading. */
export interface AiSummary {
  percent: number | null;
  tone: AiTone;
  stale: boolean;
  ageMinutes: number | null;
  provider: string | null;
  limit: string | null;
  /** Each provider's lowest balance, in provider-id order. */
  balances: AiBalance[];
}

/** Mirrors `Balance` in src-tauri/src/bar/ai_usage/view.rs. `percent` is null without a reading. */
export interface AiBalance {
  id: string;
  name: string;
  percent: number | null;
  tone: AiTone;
  stale: boolean;
  ageMinutes: number | null;
  limit: string | null;
}

/** Mirrors `AiUsageDisplay` in src-tauri/src/bar/ai_usage/mod.rs. */
export type AiDisplay = "lowest" | "byProvider";

/** Mirrors `ProviderId` in src-tauri/src/bar/ai_usage/mod.rs. */
export type AiProviderId = "claude" | "codex" | "copilot" | "antigravity";

/** Mirrors `LimitView` in src-tauri/src/bar/ai_usage/view.rs. Times are Unix seconds. */
export interface AiLimit {
  name: string;
  group: string | null;
  remaining: number;
  tone: AiTone;
  resetsAt: number | null;
  resetsInMinutes: number | null;
  /** The balance left if used evenly until the reset. */
  pace: number | null;
  /** Points under the pace line, when under it. */
  behind: number | null;
}

/** Mirrors `Warning` in src-tauri/src/bar/ai_usage/view.rs. */
export interface AiWarning {
  limit: string;
  behind: number;
  runsOutAt: number | null;
}

/** Mirrors `ProviderView` in src-tauri/src/bar/ai_usage/view.rs. */
export interface AiProvider {
  id: string;
  name: string;
  detail: string | null;
  status: "fresh" | "stale" | "none";
  ageMinutes: number | null;
  message: string | null;
  limits: AiLimit[];
  warning: AiWarning | null;
  /** Resets the provider reports. The panel shows a resets chip only when set. */
  resets?: number | null;
  /** Unix seconds when a provider that is limiting checks is checked again. */
  retryAt?: number | null;
}

/** Mirrors `Refresh` in src-tauri/src/bar/ai_usage/state.rs. */
export interface AiRefresh {
  configured: boolean;
  running: boolean;
}

/** Mirrors `Usage` in src-tauri/src/bar/ai_usage/state.rs. `providers` arrives only while the panel is open. */
export interface AiUsage {
  revision: number;
  summary: AiSummary;
  providers: AiProvider[] | null;
  refresh: AiRefresh;
  display: AiDisplay;
}

/** The event for a single bar webview. */
export function aiUsageEvent(label: string): string {
  return `bar://ai-usage/${label}`;
}

/** Gives the cached state without starting any account checks. */
export function aiUsage(): Promise<AiUsage> {
  return invoke("ai_usage");
}

/** Requests a check of every configured provider from the open panel. */
export function aiUsageRefresh(): Promise<void> {
  return invoke("ai_usage_refresh");
}
