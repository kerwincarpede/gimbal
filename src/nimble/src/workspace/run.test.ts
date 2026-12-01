import { describe, expect, it } from "vitest";
import type { Activation, ItemProgress, ItemResult, LayoutOutcome } from "./api";
import { itemState, runSummary, settledCount } from "./run";

const item = (result: ItemResult, placements?: ItemProgress["placements"]): ItemProgress => ({ id: "a", label: "Figma", result, placements });

describe("itemState", () => {
  it("shows waiting and opening items", () => {
    expect(itemState(item({ state: "pending" }), false)).toEqual({ tone: "", text: "Waiting" });
    expect(itemState(item({ state: "running" }), false)).toEqual({ tone: "opening", text: "Opening…" });
  });

  it("shows opened items and where their window went", () => {
    expect(itemState(item({ state: "completed" }), false)).toEqual({ tone: "ok", text: "✓ Opened" });
    expect(
      itemState(item({ state: "completed" }, [{ state: "restored", message: "Window restored on Desk Monitor." }]), false),
    ).toEqual({ tone: "ok", text: "✓ Opened · placed on Desk Monitor" });
    expect(itemState(item({ state: "completed" }, [{ state: "restored", message: "Moved." }]), false).text).toBe("✓ Opened · Moved.");
    expect(itemState(item({ state: "completed" }, [{ state: "fallback", message: "Used another display." }]), false).text).toBe(
      "✓ Opened · fallback display",
    );
    expect(itemState(item({ state: "completed" }, [{ state: "preserved", message: "Kept existing window." }]), false)).toEqual({
      tone: "ok",
      text: "✓ Opened · kept in place",
    });
    expect(itemState(item({ state: "skipped" }), false)).toEqual({ tone: "skip", text: "Skipped · stays as is" });
  });

  it("says Placed when rearranging", () => {
    expect(
      itemState(item({ state: "completed" }, [{ state: "restored", message: "Window restored on Laptop." }]), true).text,
    ).toBe("✓ Placed on Laptop");
    expect(itemState(item({ state: "completed" }), true).text).toBe("✓ Placed");
  });

  it("shows reused, already requested and handed-off items", () => {
    expect(itemState(item({ state: "reused" }), false)).toEqual({ tone: "ok", text: "✓ Already running" });
    expect(itemState(item({ state: "alreadyRequested" }), false)).toEqual({ tone: "ok", text: "✓ Already opening" });
    expect(itemState(item({ state: "handedOff" }), false)).toEqual({ tone: "hand", text: "↗ Handed to the system" });
  });

  it("explains skipped items, with the placement reason when rearranging", () => {
    expect(itemState(item({ state: "unavailable" }), false)).toEqual({ tone: "skip", text: "Skipped · not set up here" });
    const skipped = item({ state: "unavailable" }, [{ state: "skipped", message: "No window to move." }]);
    expect(itemState(skipped, true)).toEqual({ tone: "skip", text: "! No window to move." });
    expect(itemState(skipped, false).text).toBe("Skipped · not set up here");
    expect(itemState(item({ state: "unavailable" }), true).text).toBe("Skipped · not set up here");
    expect(itemState(item({ state: "cancelled" }), false)).toEqual({ tone: "skip", text: "Skipped" });
  });

  it("shows why an item failed", () => {
    expect(itemState(item({ state: "failed", reason: "Not found" }), false)).toEqual({ tone: "fail", text: "! Failed · Not found" });
  });
});

const activation = (results: ItemResult[], overrides: Partial<Activation> = {}): Activation => ({
  id: 1,
  profileName: "Client work",
  state: "finished",
  items: results.map((result, index) => ({ id: `i${index}`, label: `Item ${index}`, result })),
  ...overrides,
});

describe("settledCount", () => {
  it("counts items that have an answer", () => {
    expect(settledCount(activation([{ state: "pending" }, { state: "running" }, { state: "completed" }, { state: "failed", reason: "x" }]))).toBe(2);
  });
});

describe("runSummary", () => {
  it("says the workspace is ready when everything opened", () => {
    expect(runSummary(activation([{ state: "completed" }, { state: "reused" }, { state: "handedOff" }, { state: "alreadyRequested" }]))).toEqual({
      text: "Client work is ready · 4 of 4",
      bad: false,
    });
  });

  it("counts problems and skipped items", () => {
    expect(runSummary(activation([{ state: "completed" }, { state: "failed", reason: "x" }, { state: "unavailable" }]))).toEqual({
      text: "Client work is ready · 1 of 3 · 1 problem · 1 skipped",
      bad: true,
    });
    expect(runSummary(activation([{ state: "failed", reason: "x" }, { state: "failed", reason: "y" }])).text).toBe(
      "Client work is ready · 0 of 2 · 2 problems",
    );
    expect(runSummary(activation([{ state: "completed" }, { state: "cancelled" }]))).toEqual({
      text: "Client work is ready · 1 of 2 · 1 skipped",
      bad: false,
    });
  });

  it("adds a layout shortfall, but not a full restore", () => {
    const partial: LayoutOutcome = { state: "partial", message: "One window was not placed." };
    expect(runSummary(activation([{ state: "completed" }], { layout: partial }))).toEqual({
      text: "Client work is ready · 1 of 1. One window was not placed.",
      bad: true,
    });
    expect(runSummary(activation([{ state: "completed" }], { layout: { state: "restored", message: "All placed." } }))).toEqual({
      text: "Client work is ready · 1 of 1",
      bad: false,
    });
  });

  it("describes a cancelled run", () => {
    expect(runSummary(activation([{ state: "completed" }, { state: "cancelled" }], { state: "cancelled" }))).toEqual({
      text: "Cancelled · 1 opened, 1 skipped. Anything already open stays open.",
      bad: true,
    });
  });

  it("describes a rearrange by its layout outcome", () => {
    expect(runSummary(activation([], { mode: "restore" }))).toEqual({ text: "Client work's windows are in place", bad: false });
    expect(runSummary(activation([], { mode: "restore", layout: { state: "restored", message: "All windows placed." } }))).toEqual({
      text: "All windows placed.",
      bad: false,
    });
    expect(runSummary(activation([], { mode: "restore", layout: { state: "failed", message: "Could not move windows." } }))).toEqual({
      text: "Could not move windows.",
      bad: true,
    });
  });

  it("describes a warm switch run", () => {
    expect(runSummary(activation([{ state: "reused" }, { state: "skipped" }], { mode: "switch", state: "finished" }))).toEqual({
      text: "Client work is ready · 2 of 2",
      bad: false,
    });
    expect(
      runSummary(
        activation([{ state: "reused" }, { state: "unavailable" }, { state: "skipped" }], {
          mode: "switch",
          state: "finished",
          layout: { state: "partial", message: "One window skipped." },
        }),
      ),
    ).toEqual({
      text: "Client work is ready · 2 of 3 · 1 skipped. One window skipped.",
      bad: true,
    });
  });
});
