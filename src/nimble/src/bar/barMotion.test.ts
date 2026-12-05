import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { closeIntoCapsule, movePanelFromLast, PANEL_MOVING, rememberPanel } from "./barMotion";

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

function panelAt(left: number, width = 300, height = 200) {
  const panel = document.createElement("section");
  panel.className = "bar-panel";
  panel.getBoundingClientRect = () => new DOMRect(left, 40, width, height);
  return panel;
}

it("moves a panel that replaces another across from the old place, scaled by speed", () => {
  rememberPanel(panelAt(100));
  const next = panelAt(400);
  expect(movePanelFromLast(next, 1.5)).toBe(true);
  expect(animate).toHaveBeenCalledWith(
    [
      { transform: "translateX(-300px) scale(1, 1)", transformOrigin: "0 0", clipPath: "inset(0 0px 0px 0 round var(--panel-r, 16px))" },
      { transform: "none", transformOrigin: "0 0", clipPath: "inset(0 0 0 0 round var(--panel-r, 16px))" },
    ],
    { duration: 360, easing: "cubic-bezier(.3, .7, .1, 1)" },
  );
  // The remembered place is used once.
  expect(movePanelFromLast(panelAt(100), 1.5)).toBe(false);
});

it("also resizes from the old panel's size by revealing the new one", () => {
  rememberPanel(panelAt(100, 300, 200));
  expect(movePanelFromLast(panelAt(100, 400, 320), 1)).toBe(true);
  expect(animate.mock.calls[0][0][0]).toMatchObject({
    transform: "translateX(0px) scale(1, 1)",
    clipPath: "inset(0 100px 120px 0 round var(--panel-r, 16px))",
  });
});

it("shrinks into a smaller panel from the old size, where it used to jump", () => {
  rememberPanel(panelAt(100, 400, 520));
  expect(movePanelFromLast(panelAt(100, 340, 260), 1)).toBe(true);
  const [start, end] = animate.mock.calls[0][0];
  expect(start.transform).toBe(`translateX(0px) scale(${400 / 340}, 2)`);
  expect(start.clipPath).toBe("inset(0 0px 0px 0 round var(--panel-r, 16px))");
  expect(end.transform).toBe("none");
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
  expect(movePanelFromLast(panelAt(400), 1.5)).toBe(false);
  expect(animate).not.toHaveBeenCalled();
});

it("keeps native glass off a panel while it moves and gives it back when the move ends", async () => {
  let end = () => {};
  animate.mockReturnValue({ finished: new Promise<void>((resolve) => { end = resolve; }) });
  rememberPanel(panelAt(100));
  const next = panelAt(400);
  expect(movePanelFromLast(next, 1)).toBe(true);
  expect(next).toHaveClass(PANEL_MOVING);
  end();
  await Promise.resolve();
  await Promise.resolve();
  expect(next).not.toHaveClass(PANEL_MOVING);
  // It eases out without a spring, so it never passes its place.
  expect(animate.mock.calls[0][1].easing).toBe("cubic-bezier(.3, .7, .1, 1)");
});
