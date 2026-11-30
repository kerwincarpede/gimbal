import { describe, expect, it } from "vitest";
import { GRID_GHOSTS, gridRows, gridSpots, ringSpot } from "./menuLayout";

describe("Key grid places", () => {
  it("puts letters and digits where they sit on the keyboard", () => {
    const [one, q, a, z, p] = gridSpots(["1", "q", "a", "z", "p"]);
    expect([one.column, one.row]).toEqual([0, 0]);
    expect([q.column, q.row]).toEqual([0.5, 1]);
    expect([a.column, a.row]).toEqual([0.75, 2]);
    expect([z.column, z.row]).toEqual([1.25, 3]);
    expect([p.column, p.row]).toEqual([9.5, 1]);
  });

  it("ripples out from the middle of the keyboard", () => {
    const [g, h, one, m] = gridSpots(["g", "h", "1", "m"]);
    expect(g.wave).toBeLessThan(one.wave);
    expect(h.wave).toBeLessThan(m.wave);
    expect(gridSpots(["t"])[0].wave).toBe(1);
  });

  it("lines up keys with no place on the keyboard in the rows below", () => {
    const spots = gridSpots(["a", "A", "F5", "Numpad1", "-"]);
    expect(spots.map((spot) => [spot.column, spot.row])).toEqual([
      [0.75, 2],
      [0, 4],
      [1, 4],
      [2, 4],
      [3, 4],
    ]);
    expect(gridRows(spots)).toBe(5);
  });

  it("wraps a long run of such keys and grows the grid to fit", () => {
    const keys = Array.from({ length: 12 }, (_, i) => `F${i + 1}`);
    const spots = gridSpots(keys);
    expect([spots[9].column, spots[9].row]).toEqual([9, 4]);
    expect([spots[10].column, spots[10].row]).toEqual([0, 5]);
    expect(gridRows(spots)).toBe(6);
  });

  it("keeps the four keyboard rows when every key has its place", () => {
    expect(gridRows(gridSpots(["a"]))).toBe(4);
    expect(gridRows([])).toBe(4);
  });

  it("outlines the whole letter and number block", () => {
    expect(GRID_GHOSTS).toHaveLength(36);
    expect(GRID_GHOSTS[0]).toEqual({ key: "1", column: 0, row: 0 });
  });
});

describe("Ring places", () => {
  it("starts at the top and goes clockwise", () => {
    expect(ringSpot(0, 4)).toEqual({ x: 0, y: -124 });
    expect(ringSpot(1, 4)).toEqual({ x: 124, y: 0 });
    expect(ringSpot(2, 4)).toEqual({ x: 0, y: 124 });
    expect(ringSpot(3, 4)).toEqual({ x: -124, y: 0 });
  });

  it("takes another radius, and one key sits at the top", () => {
    expect(ringSpot(0, 1, 50)).toEqual({ x: 0, y: -50 });
    expect(ringSpot(0, 0)).toEqual({ x: 0, y: -124 });
  });
});
