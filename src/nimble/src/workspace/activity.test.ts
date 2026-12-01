import { describe, expect, it } from "vitest";
import type { ActivityEntry } from "./api";
import { activityText, when } from "./activity";

const time = (date: Date) => date.toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" });

describe("when", () => {
  const now = new Date(2026, 10, 5, 12, 0).getTime();

  it("says Today for a run earlier today", () => {
    const at = new Date(2026, 10, 5, 9, 12);
    expect(when(at.getTime(), now)).toBe(`Today ${time(at)}`);
  });

  it("says Yesterday for a run the day before, even late at night", () => {
    const at = new Date(2026, 10, 4, 23, 59);
    expect(when(at.getTime(), now)).toBe(`Yesterday ${time(at)}`);
  });

  it("gives the date for older runs", () => {
    const at = new Date(2026, 10, 2, 18, 40);
    const day = at.toLocaleDateString(undefined, { weekday: "short", day: "numeric", month: "short" });
    expect(when(at.getTime(), now)).toBe(`${day} ${time(at)}`);
  });

  it("compares with the current time by default", () => {
    expect(when(Date.now())).toMatch(/^Today /);
  });
});

describe("activityText", () => {
  const entry = (overrides: Partial<ActivityEntry>): ActivityEntry => ({
    at: 0,
    mode: "activate",
    state: "finished",
    total: 4,
    done: 4,
    note: null,
    ...overrides,
  });

  it("warns about a cancelled run", () => {
    expect(activityText(entry({ state: "cancelled", done: 2 }))).toEqual({ text: "Cancelled after 2 opened", tone: "warn" });
  });

  it("describes a rearrange or warm switch with or without a shortfall", () => {
    expect(activityText(entry({ mode: "restore" }))).toEqual({ text: "Windows rearranged", tone: "" });
    expect(activityText(entry({ mode: "restore", note: "One window was not found." }))).toEqual({
      text: "One window was not found.",
      tone: "warn",
    });
    expect(activityText(entry({ mode: "switch" }))).toEqual({ text: "Switched · 4 of 4 ready", tone: "" });
    expect(activityText(entry({ mode: "switch", done: 3, note: "Docs skipped." }))).toEqual({
      text: "Switched · 3 of 4 ready · Docs skipped.",
      tone: "warn",
    });
  });

  it("counts what an activation opened", () => {
    expect(activityText(entry({}))).toEqual({ text: "4 of 4 opened", tone: "" });
  });

  it("warns about a shortfall and informs about reused apps", () => {
    expect(activityText(entry({ done: 3, note: "Figma failed." }))).toEqual({ text: "3 of 4 opened · Figma failed.", tone: "warn" });
    expect(activityText(entry({ note: "Slack was already running." }))).toEqual({
      text: "4 of 4 opened · Slack was already running.",
      tone: "info",
    });
  });
});
