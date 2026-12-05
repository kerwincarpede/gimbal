import { describe, expect, it } from "vitest";
import { arrangeWidgets, moveWidget, setWidgetEnabled, widgetGroups, type WidgetDefinition } from "./widgets";

const available: WidgetDefinition[] = [
  { id: "app", label: "Front app", group: "left", defaultEnabled: true },
  { id: "workspaces", label: "Workspaces", group: "centre", defaultEnabled: true },
  { id: "clock", label: "Clock", group: "right", defaultEnabled: true },
  { id: "memory", label: "Memory", group: "right", defaultEnabled: false },
];

describe("widget slots", () => {
  it("uses the default order and choices when nothing is saved", () => {
    expect(arrangeWidgets([], available).map(({ id, enabled }) => [id, enabled])).toEqual([
      ["app", true],
      ["workspaces", true],
      ["clock", true],
      ["memory", false],
    ]);
    expect(widgetGroups([], available)).toEqual({ left: ["app"], centre: ["workspaces"], right: ["clock"] });
  });

  it("keeps the saved order, drops unknown ids and adds widgets it has not seen in their default place", () => {
    const saved = [
      { id: "clock", enabled: true },
      { id: "gone", enabled: true },
      { id: "app", enabled: false },
      { id: "clock", enabled: false },
    ];
    expect(arrangeWidgets(saved, available).map(({ id }) => id)).toEqual(["workspaces", "clock", "app", "memory"]);
    expect(widgetGroups(saved, available)).toEqual({ left: [], centre: ["workspaces"], right: ["clock"] });
  });

  it("puts a widget added later before the saved ones that follow it", () => {
    const saved = [{ id: "workspaces", enabled: true }, { id: "clock", enabled: true }];
    expect(arrangeWidgets(saved, available).map(({ id }) => id)).toEqual(["app", "workspaces", "clock", "memory"]);
  });

  it("moves and hides one widget and returns the whole order", () => {
    const choices = arrangeWidgets([], available);
    expect(moveWidget(choices, "clock", -1).map(({ id }) => id)).toEqual(["app", "clock", "workspaces", "memory"]);
    expect(moveWidget(choices, "app", -1).map(({ id }) => id)).toEqual(["app", "workspaces", "clock", "memory"]);
    expect(moveWidget(choices, "missing", 1)).toHaveLength(4);
    expect(setWidgetEnabled(choices, "memory", true).find(({ id }) => id === "memory")?.enabled).toBe(true);
  });
});
