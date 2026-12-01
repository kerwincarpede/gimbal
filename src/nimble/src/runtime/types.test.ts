import { describe, expect, it } from "vitest";
import { MAX_URLS, blankTarget, linksOf, linksTarget, targetProblem } from "./types";

describe("website lists", () => {
  it("keeps one address a website and makes more a list", () => {
    expect(linksTarget(["https://a.example"])).toEqual({ type: "url", url: "https://a.example" });
    expect(linksTarget(["https://a.example", "https://b.example"])).toEqual({ type: "urls", urls: ["https://a.example", "https://b.example"] });
    expect(linksOf({ type: "url", url: "https://a.example" })).toEqual(["https://a.example"]);
    expect(linksOf({ type: "urls", urls: ["x:1", "y:2"] })).toEqual(["x:1", "y:2"]);
    expect(blankTarget("urls", "linux")).toEqual({ type: "urls", urls: ["", ""] });
  });

  it("needs two to fifty full addresses, as the backend does", () => {
    const good = "https://a.example";
    expect(targetProblem({ type: "urls", urls: [good, good] }, "macos")).toBeNull();
    expect(targetProblem({ type: "urls", urls: [good] }, "macos")).toBe("Add at least two websites.");
    expect(targetProblem({ type: "urls", urls: [good, "example.com"] }, "macos")).toMatch(/every website/);
    expect(targetProblem({ type: "urls", urls: Array(MAX_URLS + 1).fill(good) }, "macos")).toBe("Open at most 50 websites with one action.");
  });
});
