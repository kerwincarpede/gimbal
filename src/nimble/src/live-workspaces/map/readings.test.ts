import { describe, expect, it } from "vitest";
import { hiddenReadings, widgetId } from "./readings";

describe("hiddenReadings", () => {
  it("lists the readings each display hides, using the bar's defaults for unsaved ones", () => {
    const displays = [
      { id: "A", name: "HISENSE", notched: false, layout: "auto" as const, widgets: [{ id: "memory", enabled: false }, { id: "ai", enabled: true }] },
      { id: "B", name: "Built-in", notched: true, layout: "auto" as const, widgets: [] },
    ];
    expect(hiddenReadings(displays)).toEqual({ A: ["memory"], B: ["aiUsage"] });
  });

  it("maps AI usage to the bar's ai widget", () => {
    expect(widgetId("aiUsage")).toBe("ai");
    expect(widgetId("clock")).toBe("clock");
  });
});
