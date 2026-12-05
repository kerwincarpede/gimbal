import { describe, expect, it } from "vitest";
import { placeDisplays, sampleWindows } from "./layout";

const screen = (id: string, x: number, width: number, height: number, primary = false) =>
  ({ id, name: id, primary, workArea: { x, y: 0, width, height } });

describe("placeDisplays", () => {
  it("orders displays by frame, aligns them along the bottom and picks bar sizes", () => {
    const { placed } = placeDisplays([screen("B", 2000, 1600, 1000, true), screen("A", 0, 1080, 1920), screen("C", 4000, 600, 400), screen("D", 5000, 300, 200)], 4000);
    expect(placed.map(({ display }) => display.id)).toEqual(["A", "B", "C", "D"]);
    expect(placed[0].portrait).toBe(true);
    expect(placed[1].rect.y + placed[1].rect.height).toBeCloseTo(placed[0].rect.y + placed[0].rect.height);
    expect(placed.map(({ bar }) => bar)).toEqual(["full", "full", "compact", "numbers"]);
  });

  it("fits four displays in a row, scales down to 20% and then scrolls", () => {
    const four = placeDisplays([screen("A", 0, 1080, 1920), screen("B", 1080, 2560, 1440), screen("C", 3640, 1512, 982), screen("D", 5152, 2560, 1440)], 640);
    expect(four.scrolls).toBe(false);
    expect(four.width).toBeLessThanOrEqual(640);
    const wide = placeDisplays([screen("A", 0, 3000, 1000), screen("B", 3000, 3000, 1000)], 300);
    expect(wide.scale).toBeCloseTo(0.2);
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
  it("draws a given number of windows, one filling the area and the rest stacked beside the first, up to six", () => {
    expect(sampleWindows(area, "tiles", 4, false, 0)).toEqual([]);
    expect(sampleWindows(area, "tiles", 4, false, 1)).toEqual([{ x: 4, y: 4, width: 292, height: 192 }]);
    const four = sampleWindows(area, "tiles", 4, false, 4);
    expect(four).toHaveLength(4);
    expect(four[3].y + four[3].height).toBeCloseTo(196);
    expect(sampleWindows(area, "tiles", 4, false, 9)).toHaveLength(6);
  });

  it("stacks portrait windows and offsets accordion windows", () => {
    const portrait = sampleWindows({ x: 0, y: 0, width: 100, height: 200 }, "tiles", 4, true);
    expect(portrait[1].y).toBeGreaterThan(portrait[0].y);
    const accordion = sampleWindows(area, "accordion", 4, false);
    expect(accordion[1].x).toBeGreaterThan(accordion[0].x);
    expect(accordion[1].height).toBe(accordion[0].height);
  });
});
