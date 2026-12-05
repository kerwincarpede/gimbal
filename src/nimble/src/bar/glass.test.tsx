import { act, render } from "@testing-library/react";
import { useRef } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { mockCommands } from "../test/mockCommands";
import { MOTION_EVENT } from "./barMotion";
import { clipInsets, glassRects, glassSelector, useGlass } from "./glass";

let frames: FrameRequestCallback[] = [];
const flush = () => act(() => {
  const due = frames;
  frames = [];
  for (const callback of due) callback(0);
});

beforeEach(() => {
  frames = [];
  vi.stubGlobal("requestAnimationFrame", (callback: FrameRequestCallback) => frames.push(callback));
  vi.stubGlobal("cancelAnimationFrame", () => {});
});

afterEach(() => vi.unstubAllGlobals());

it("asks for glass behind capsules and panels under Glass, and the sleeve when it is glass", () => {
  expect(glassSelector("glass", "black")).toBe(".bar-cap, .bar-panel");
  expect(glassSelector("black", "glass")).toBe(".bar-capsules .bar-centre");
  expect(glassSelector("black", "black")).toBe(":not(*)");
});

it("reports each visible capsule's rect with its top and bottom corner radii", () => {
  const root = document.createElement("main");
  root.innerHTML = '<div class="bar-cap" style="border-bottom-left-radius: 10px; border-top-left-radius: 0px"></div><div class="bar-cap"></div>';
  document.body.append(root);
  const [shown, hidden] = root.querySelectorAll<HTMLElement>(".bar-cap");
  shown.getBoundingClientRect = () => new DOMRect(8.4, 4, 120, 32);
  hidden.getBoundingClientRect = () => new DOMRect(0, 0, 0, 0);
  expect(glassRects(root, "glass", "black")).toEqual([{ x: 8, y: 4, width: 120, height: 32, radius: 10, topRadius: 0, alpha: 1 }]);
  root.remove();
});

it("reads an inset clip in pixels or percentages, expanding shorthand as margins do", () => {
  expect(clipInsets("none", 400, 300)).toEqual([0, 0, 0, 0]);
  expect(clipInsets("inset(0px 12px 30px 0px round 16px)", 400, 300)).toEqual([0, 12, 30, 0]);
  expect(clipInsets("inset(0px 0px 70% round 16px)", 400, 300)).toEqual([0, 0, 210, 0]);
  expect(clipInsets("inset(10px)", 400, 300)).toEqual([10, 10, 10, 10]);
});

it("follows a panel's scale, clip and opacity, so the glass fades and grows with it", () => {
  const root = document.createElement("main");
  root.innerHTML = '<section class="bar-panel" style="clip-path: inset(0px 0px 50% 0px); opacity: 0.4"></section>';
  document.body.append(root);
  const panel = root.querySelector<HTMLElement>(".bar-panel")!;
  Object.defineProperty(panel, "offsetWidth", { value: 400 });
  Object.defineProperty(panel, "offsetHeight", { value: 300 });
  // Scaled to 90% around its top-left corner.
  panel.getBoundingClientRect = () => new DOMRect(10, 50, 360, 270);
  expect(glassRects(root, "glass", "black")).toEqual([{ x: 10, y: 50, width: 360, height: 135, radius: 0, topRadius: 0, alpha: 0.4 }]);
  root.remove();
});

let left = 10;
let moving = false;
/** The opening's animations stay in effect after they finish, because they fill. */
const finishedOpening = { pending: false, playState: "finished" } as Animation;
const running = { pending: false, playState: "running" } as Animation;

function Bar({ theme }: { theme: string }) {
  const root = useRef<HTMLElement>(null);
  useGlass(root, theme, "black", "capsules");
  return (
    <main ref={(element) => {
      root.current = element;
      if (element) element.getAnimations = () => (moving ? [finishedOpening, running] : [finishedOpening]);
    }}>
      <div className="bar-cap" ref={(element) => {
        if (element) element.getBoundingClientRect = () => new DOMRect(left, 4, 100, 32);
      }} />
    </main>
  );
}

it("reports at most once a frame, only on change, follows a scripted move and clears on Black", async () => {
  const calls = mockCommands({ bar_glass_update: () => null });
  const reports = () => calls.filter(({ cmd }) => cmd === "bar_glass_update").map(({ payload }) => (payload as { rects: { x: number }[] }).rects.map((rect) => rect.x));
  const { rerender, container } = render(<Bar theme="glass" />);
  await flush();
  expect(reports()).toEqual([[10]]);
  await flush();
  expect(reports()).toEqual([[10]]);

  // A scripted panel move: reported every frame until it stops.
  moving = true;
  act(() => { container.querySelector("main")?.dispatchEvent(new Event(MOTION_EVENT)); });
  left = 40;
  await flush();
  left = 70;
  await flush();
  moving = false;
  left = 90;
  await flush();
  await flush();
  expect(reports()).toEqual([[10], [40], [70], [90]]);

  // At rest, with only the finished opening left, no more frames are asked for.
  expect(frames).toHaveLength(0);

  rerender(<Bar theme="black" />);
  const all = reports();
  expect(all[all.length - 1]).toEqual([]);
});
