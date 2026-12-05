import { readFileSync } from "node:fs";
import { expect, it } from "vitest";
import { DEFAULT_PRESET, storedPreset } from "./preset";
import { presetStyle } from "./presetStyle";

const css = readFileSync("src/bar/motion.css", "utf8");

it("scales every bar duration by the preset's speed", () => {
  for (const token of ["--motion-fast", "--motion-base", "--motion-slow"]) {
    expect(css).toMatch(new RegExp(`${token}: calc\\(\\d+ms \\* var\\(--motion-speed`));
  }
  const look = presetStyle(storedPreset({ ...DEFAULT_PRESET, speed: 0.5, bounce: 0, stagger: 20, intro: false }));
  expect(look.style["--motion-speed"]).toBe("0.5");
  expect(look.style["--motion-spring"]).toBe("cubic-bezier(.34, 1.00, .64, 1)");
  expect(look.style["--motion-stagger"]).toBe("20ms");
  expect(look.data["data-intro"]).toBeUndefined();
  expect(presetStyle(undefined).data["data-intro"]).toBe("");
});

it("makes every bar animation and transition instant under Reduce motion", () => {
  const reduced = css.slice(css.indexOf("@media (prefers-reduced-motion: reduce)"));
  expect(reduced).toContain("animation: none !important");
  expect(reduced).toContain("transition: none !important");
  for (const part of [".bar-cap", ".bar-centre", ".bar-slot", ".bar-panel"]) expect(reduced).toContain(part);
  // Only transform, opacity and clip-path move.
  const animated = [...css.matchAll(/transition: (\w[\w-]*)/g)].map((match) => match[1]);
  expect(animated.every((property) => property === "transform" || property === "none")).toBe(true);
});
