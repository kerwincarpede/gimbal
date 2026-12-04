import { describe, expect, it } from "vitest";
import { cpuHistoryPlot } from "./history";

describe("last-minute CPU history", () => {
  it("doesn't plot missing history and leaves room for earlier points on startup", () => {
    expect(cpuHistoryPlot([])).toBeNull();
    const single = cpuHistoryPlot([0]);
    expect(single).toMatchObject({ average: 0, peak: 0, stroke: "115,98 118,98" });
    const short = cpuHistoryPlot([0, 50]);
    expect(short).toMatchObject({ average: 25, peak: 50, stroke: "114,98 118,2" });
  });

  it("shows only the latest thirty samples and keeps the timeline aligned", () => {
    const plot = cpuHistoryPlot([100, ...Array<number>(29).fill(0), 30]);
    expect(plot).toMatchObject({ average: 1, peak: 30 });
    expect(plot?.stroke.split(" ")).toHaveLength(30);
    expect(plot?.stroke).toMatch(/^2,98 .* 118,/);
    expect(plot?.fill).toMatch(/^2,100 .* 118,100$/);
  });

  it("keeps a fixed scale when given one", () => {
    expect(cpuHistoryPlot([0, 50], 100)?.stroke).toBe("114,98 118,50");
  });
});
