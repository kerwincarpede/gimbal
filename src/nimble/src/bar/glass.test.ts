import { expect, it } from "vitest";
import { glassRects, glassSelector } from "./glass";

it("asks for glass behind capsules and panels under Glass, and the sleeve when it is glass", () => {
  expect(glassSelector("glass", "black")).toBe(".bar-cap, .bar-panel");
  expect(glassSelector("black", "glass")).toBe(".bar-capsules .bar-centre");
  expect(glassSelector("black", "black")).toBe(":not(*)");
});

it("reports each visible capsule's rect and corner radius", () => {
  const root = document.createElement("main");
  root.innerHTML = '<div class="bar-cap" style="border-radius: 10px"></div><div class="bar-cap"></div>';
  document.body.append(root);
  const [shown, hidden] = root.querySelectorAll<HTMLElement>(".bar-cap");
  shown.getBoundingClientRect = () => new DOMRect(8.4, 4, 120, 32);
  hidden.getBoundingClientRect = () => new DOMRect(0, 0, 0, 0);
  expect(glassRects(root, "glass", "black")).toEqual([{ x: 8, y: 4, width: 120, height: 32, radius: 10 }]);
  root.remove();
});
