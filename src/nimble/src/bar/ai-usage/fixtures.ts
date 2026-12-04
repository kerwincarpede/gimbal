import type { AiLimit, AiProvider, AiSummary, AiUsage } from "./api";

export const noSummary: AiSummary = { percent: null, tone: "ok", stale: false, ageMinutes: null, provider: null, limit: null, balances: [] };

export function limit(overrides: Partial<AiLimit> = {}): AiLimit {
  return {
    name: "Weekly",
    group: null,
    remaining: 64,
    tone: "ok",
    resetsAt: null,
    resetsInMinutes: null,
    pace: null,
    behind: null,
    ...overrides,
  };
}

export function provider(overrides: Partial<AiProvider> = {}): AiProvider {
  return {
    id: "claude",
    name: "Claude",
    detail: null,
    status: "fresh",
    ageMinutes: 1,
    message: null,
    limits: [limit()],
    warning: null,
    ...overrides,
  };
}

export function usage(overrides: Partial<AiUsage> = {}): AiUsage {
  return {
    revision: 1,
    summary: { ...noSummary, percent: 64, provider: "Claude", limit: "Weekly" },
    providers: null,
    path: "/Users/me/.config/nimble/widgets/ai-usage.json",
    refresh: { configured: true, running: false, error: null },
    display: "lowest",
    ...overrides,
  };
}
