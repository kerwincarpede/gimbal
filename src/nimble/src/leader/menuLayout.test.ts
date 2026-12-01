import { describe, expect, it } from "vitest";
import { GRID_GHOSTS, RING_BOXES, gridSpots, ringLayout, ringSpot } from "./menuLayout";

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

  it("sends keys with no place on the keyboard to the rows below", () => {
    const spots = gridSpots(["a", "A", "F5", "Numpad1", "-"]);
    expect(spots.map((spot) => spot.extra)).toEqual([false, true, true, true, true]);
    expect(spots.map((spot) => [spot.column, spot.row])).toEqual([
      [0.75, 2],
      [0, 4],
      [1, 4],
      [2, 4],
      [3, 4],
    ]);
  });

  it("wraps a long run of such keys", () => {
    const spots = gridSpots(Array.from({ length: 12 }, (_, i) => `F${i + 1}`));
    expect(spots.every((spot) => spot.extra)).toBe(true);
    expect([spots[10].column, spots[10].row]).toEqual([0, 5]);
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

  it("shrinks its keys as a menu grows, then splits into two rings", () => {
    expect(ringLayout(8).tier).toBe("full");
    expect(ringLayout(9).tier).toBe("mid");
    expect(ringLayout(12).tier).toBe("mid");
    const big = ringLayout(26);
    expect(big.tier).toBe("small");
    const ring = (radius: number) => big.spots.filter(({ x, y }) => Math.abs(Math.hypot(x, y) - radius) < 1.5).length;
    expect([ring(150), ring(108)]).toEqual([16, 10]);
    expect(ringLayout(0).spots).toEqual([]);
  });

  it("never overlaps two keys, up to 37", () => {
    for (let count = 1; count <= 37; count += 1) {
      const { tier, spots } = ringLayout(count);
      const { width, height } = RING_BOXES[tier];
      expect(spots).toHaveLength(count);
      for (let a = 0; a < count; a += 1) {
        // Every key stays inside the 340 px circle, outside the 112 px hub.
        const reach = Math.hypot(spots[a].x, spots[a].y);
        expect(reach + Math.min(width, height) / 2, `key ${a} of ${count}`).toBeLessThanOrEqual(170);
        expect(reach - Math.min(width, height) / 2, `key ${a} of ${count}`).toBeGreaterThan(56);
        for (let b = a + 1; b < count; b += 1) {
          const apart = Math.abs(spots[a].x - spots[b].x) >= width || Math.abs(spots[a].y - spots[b].y) >= height;
          expect(apart, `keys ${a} and ${b} of ${count}`).toBe(true);
        }
      }
    }
  });
});
