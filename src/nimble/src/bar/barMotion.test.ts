import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { closeIntoCapsule, movePanelFromLast, rememberPanel, spring } from "./barMotion";

const originalAnimate = Element.prototype.animate;
const animate = vi.fn();

beforeEach(() => {
  animate.mockReset().mockReturnValue({ finished: Promise.resolve() });
  Element.prototype.animate = animate;
  vi.stubGlobal("matchMedia", () => ({ matches: false }));
});

afterEach(() => {
  Element.prototype.animate = originalAnimate;
  vi.unstubAllGlobals();
});

function panelAt(left: number) {
  const panel = document.createElement("section");
  panel.className = "bar-panel";
  panel.getBoundingClientRect = () => new DOMRect(left, 40, 300, 200);
  return panel;
}

it("moves a panel that replaces another across from the old place, scaled by speed", () => {
  rememberPanel(panelAt(100));
  const next = panelAt(400);
  expect(movePanelFromLast(next, 1.5, 0)).toBe(true);
  expect(animate).toHaveBeenCalledWith(
    [{ transform: "translateX(-300px)" }, { transform: "none" }],
    { duration: 360, easing: spring(0) },
  );
  // The remembered place is used once.
  expect(movePanelFromLast(panelAt(100), 1.5, 0)).toBe(false);
});

it("shrinks the panel into its capsule before closing, and closes at once under Reduce motion", async () => {
  const bar = document.createElement("main");
  bar.append(panelAt(0));
  await closeIntoCapsule(bar, 2);
  expect(animate).toHaveBeenCalledTimes(1);
  expect(animate.mock.calls[0][1]).toMatchObject({ duration: 280 });

  vi.stubGlobal("matchMedia", () => ({ matches: true }));
  animate.mockClear();
  expect(closeIntoCapsule(bar, 2)).toBeNull();
  rememberPanel(panelAt(100));
  expect(movePanelFromLast(panelAt(400), 1.5, 0)).toBe(false);
  expect(animate).not.toHaveBeenCalled();
});
