import { describe, expect, it } from "vitest";
import { placeDisplays, sampleWindows } from "./layout";

const screen = (id: string, x: number, width: number, height: number, primary = false) =>
  ({ id, name: id, primary, workArea: { x, y: 0, width, height } });

describe("placeDisplays", () => {
  it("orders displays by frame, aligns them along the bottom and picks bar sizes", () => {
    const { placed } = placeDisplays([screen("B", 2000, 1600, 1000, true), screen("A", 0, 1080, 1920), screen("C", 4000, 250, 200), screen("D", 5000, 160, 100)], 4000);
    expect(placed.map(({ display }) => display.id)).toEqual(["A", "B", "C", "D"]);
    expect(placed[0].portrait).toBe(true);
    expect(placed[1].rect.y + placed[1].rect.height).toBeCloseTo(placed[0].rect.y + placed[0].rect.height);
    expect(placed.map(({ bar }) => bar)).toEqual(["full", "full", "compact", "numbers"]);
  });

  it("scales down to 42% and then scrolls", () => {
    const wide = placeDisplays([screen("A", 0, 3000, 1000), screen("B", 3000, 3000, 1000)], 300);
    expect(wide.scale).toBeCloseTo(0.42);
    expect(wide.scrolls).toBe(true);
    expect(placeDisplays([screen("A", 0, 1000, 600)], 2000).scale).toBe(1);
    expect(placeDisplays([], 500).placed).toEqual([]);
  });
});

describe("sampleWindows", () => {
  const area = { x: 0, y: 0, width: 300, height: 200 };
  it("draws three tiles on a monitor and two on a laptop", () => {
    expect(sampleWindows(area, "tiles", 4, false)).toHaveLength(3);
    expect(sampleWindows(area, "tiles", 4, true)).toHaveLength(2);
  });
  it("stacks portrait windows and offsets accordion windows", () => {
    const portrait = sampleWindows({ x: 0, y: 0, width: 100, height: 200 }, "tiles", 4, true);
    expect(portrait[1].y).toBeGreaterThan(portrait[0].y);
    const accordion = sampleWindows(area, "accordion", 4, false);
    expect(accordion[1].x).toBeGreaterThan(accordion[0].x);
    expect(accordion[1].height).toBe(accordion[0].height);
  });
});
