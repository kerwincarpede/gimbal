import { fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import Guide from "./Guide";
import { guideHidden, guideSteps, setGuideHidden } from "./guideSteps";

const row = { name: "Mail", color: null, display: "", enter: [], leave: [], keys: [], benches: [], commands: [] };

describe("setup guide", () => {
  beforeEach(() => localStorage.clear());

  it("has five steps on macOS and three elsewhere, each changing as you go", () => {
    expect(guideSteps([], null, true, false).map((step) => step.done)).toEqual([false, false, false, false, false]);
    const steps = guideSteps([{ ...row, display: "D" }], { shortcuts: { direct: { "Alt+1": "workspace-switch Mail" } } }, true, true);
    expect(steps.map((step) => step.done)).toEqual([true, true, true, true, false]);
    expect(guideSteps([], null, false, false).map((step) => step.title)).toEqual(["Make a Workspace", "Choose its display", "Pick a focus highlight"]);
  });

  it("opens each step and hides with Not now", () => {
    const onOpen = vi.fn();
    const onCreate = vi.fn();
    const onHide = vi.fn();
    render(<Guide steps={guideSteps([row], null, true, false)} onOpen={onOpen} onCreate={onCreate} onHide={onHide} />);
    expect(screen.getByText("Setup 1 of 5")).toBeVisible();
    fireEvent.click(screen.getByRole("button", { name: "Show the bar" }));
    expect(onOpen).toHaveBeenLastCalledWith({ kind: "bar", display: null });
    fireEvent.click(screen.getByRole("button", { name: "Pick a focus highlight" }));
    expect(onOpen).toHaveBeenLastCalledWith({ kind: "focus" });
    expect(guideSteps([row], null, true, false)[4].done).toBe(true);
    fireEvent.click(screen.getByRole("button", { name: /Make a Workspace/ }));
    expect(onCreate).toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Not now" }));
    expect(onHide).toHaveBeenCalled();
    setGuideHidden(true);
    expect(guideHidden()).toBe(true);
    setGuideHidden(false);
    expect(guideHidden()).toBe(false);
  });
});
