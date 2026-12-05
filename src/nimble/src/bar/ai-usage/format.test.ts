import { describe, expect, it } from "vitest";
import { ageText, balanceText, checkedText, limitName, providerRank, resetsInText, resetsText, runsOutText, summaryText, warningText } from "./format";
import { noSummary } from "./fixtures";

describe("AI usage text", () => {
  it("rounds an age down to its largest unit", () => {
    expect([0, 5, 59, 60, 125, 60 * 47, 60 * 48 + 30].map(ageText)).toEqual(["just now", "5 min", "59 min", "1 h", "2 h", "47 h", "2 d"]);
    expect(checkedText(33)).toBe("Checked 33 min ago");
    expect(checkedText(null)).toBe("Checked at an unknown time");
  });

  it("says when a limit resets", () => {
    expect(resetsText(null)).toBeNull();
    expect([0, 45, 60, 130, 24 * 60, 3 * 24 * 60 + 4 * 60].map(resetsText)).toEqual([
      "Resets now", "Resets in 45 min", "Resets in 1 h", "Resets in 2 h 10 min", "Resets in 1 d", "Resets in 3 d 4 h",
    ]);
  });

  it("names the weekday a limit runs out, or the time when that is today", () => {
    const now = new Date(2026, 11, 2, 9, 0, 0);
    const today = new Date(2026, 11, 2, 17, 30, 0).getTime() / 1000;
    const saturday = new Date(2026, 11, 5, 8, 0, 0).getTime() / 1000;
    expect(runsOutText(today, now)).toMatch(/^at \d/);
    expect(runsOutText(saturday, now)).toBe("on Saturday");
    expect(warningText({ limit: "Weekly", behind: 18, runsOutAt: saturday }, now))
      .toBe("Weekly is 18% behind pace. At this rate it runs out on Saturday.");
    expect(warningText({ limit: "Daily", behind: 4, runsOutAt: null }, now)).toBe("Daily is 4% behind pace.");
  });

  it("describes the ring in words", () => {
    expect(summaryText(noSummary)).toBe("AI usage: no reading");
    expect(summaryText({ ...noSummary, percent: 35, provider: "Gemini", limit: "Daily" })).toBe("AI usage: 35% left (Gemini Daily)");
    expect(summaryText({ ...noSummary, percent: 35, provider: "Gemini", limit: "Daily", stale: true, ageMinutes: 33 }))
      .toBe("AI usage: 35% left (Gemini Daily), 33 min old");
  });
});

describe("balanceText", () => {
  it("names the provider, its limiting window and a stale reading's age", () => {
    const balance = { id: "claude", name: "Claude", percent: 64, tone: "ok", stale: false, ageMinutes: null, limit: "Weekly" } as const;
    expect(balanceText(balance)).toBe("Claude: 64% left (Weekly)");
    expect(balanceText({ ...balance, limit: null, stale: true })).toBe("Claude: 64% left, stale");
    expect(balanceText({ ...balance, stale: true, ageMinutes: 120 })).toBe("Claude: 64% left (Weekly), 2 h old");
    expect(balanceText({ ...balance, percent: null })).toBe("Claude: no reading");
  });
});

describe("the panel's compact columns", () => {
  it("writes a reset time without a label", () => {
    expect(resetsInText(null)).toBeNull();
    expect(resetsInText(0)).toBe("now");
    expect(resetsInText(45)).toBe("45 min");
    expect(resetsInText(130)).toBe("2 h 10 min");
    expect(resetsInText(180)).toBe("3 h");
    expect(resetsInText(60 * 76)).toBe("3 d 4 h");
    expect(resetsInText(60 * 48)).toBe("2 d");
  });

  it("splits a limit's name from its muted window", () => {
    expect(limitName("5-hour", null)).toEqual({ main: "Session", window: "5 h", group: null });
    expect(limitName("Weekly", null)).toEqual({ main: "Weekly", window: null, group: null });
    expect(limitName("Weekly", "Gemini Models")).toEqual({ main: "Weekly", window: null, group: "Gemini Models" });
    expect(limitName("5-hour", "Gemini Models")).toEqual({ main: "Session", window: "5 h", group: "Gemini Models" });
  });

  it("orders providers as the studio does, with unknown ones last", () => {
    const ids = ["antigravity", "other", "claude", "copilot", "codex"];
    expect([...ids].sort((a, b) => providerRank(a) - providerRank(b))).toEqual(["claude", "codex", "copilot", "antigravity", "other"]);
  });
});
