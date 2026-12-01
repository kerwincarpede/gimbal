import { render } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import NimbleMark from "./NimbleMark";

describe("NimbleMark", () => {
  it("is decorative and drawn at the requested size", () => {
    const { container } = render(<NimbleMark size={18} />);
    const svg = container.querySelector("svg");
    expect(svg).toHaveAttribute("aria-hidden", "true");
    expect(svg).toHaveAttribute("focusable", "false");
    expect(svg).toHaveAttribute("width", "18");
    expect(svg).toHaveAttribute("height", "18");
  });

  it("draws the slot and window buttons only where they can be seen", () => {
    const small = render(<NimbleMark size={22} />).container;
    expect(small.querySelector(".mark-slot")).toBeNull();
    expect(small.querySelector(".mark-dots")).toBeNull();
    expect(small.querySelector(".mark-stray")).not.toBeNull();

    const large = render(<NimbleMark size={96} />).container;
    expect(large.querySelector(".mark-slot")).not.toBeNull();
    expect(large.querySelectorAll(".mark-dots circle")).toHaveLength(2);
  });

  it("stays still until asked to land", () => {
    const { container } = render(<NimbleMark size={22} />);
    expect(container.querySelector("svg")).not.toHaveClass("land");
  });

  it("lands when it appears, if asked", () => {
    const { container } = render(<NimbleMark size={132} enter />);
    expect(container.querySelector("svg")).toHaveClass("land");
  });

  it("lands again on each cue by drawing itself afresh", () => {
    const { container, rerender } = render(<NimbleMark size={22} cue={0} />);
    const first = container.querySelector("svg");
    expect(first).not.toHaveClass("land");

    rerender(<NimbleMark size={22} cue={1} />);
    const second = container.querySelector("svg");
    expect(second).toHaveClass("land");
    expect(second).not.toBe(first);

    rerender(<NimbleMark size={22} cue={2} />);
    expect(container.querySelector("svg")).not.toBe(second);
  });

  it("takes a pose, and swaps in a fresh tile only while swapping", () => {
    const { container, rerender } = render(<NimbleMark size={44} pose="float" />);
    expect(container.querySelector("svg")).toHaveClass("pose-float");
    expect(container.querySelectorAll(".mark-stray")).toHaveLength(1);

    rerender(<NimbleMark size={44} pose="swap" />);
    expect(container.querySelector("svg")).toHaveClass("pose-swap");
    expect(container.querySelectorAll(".mark-stray")).toHaveLength(2);
  });

  it("fills its slot by the amount given, kept between empty and full", () => {
    const level = (fill: number | null, size = 44) => {
      const { container } = render(<NimbleMark size={size} fill={fill} />);
      return (container.querySelector(".mark-fill") as SVGElement | null)?.style.getPropertyValue("--fill") ?? null;
    };
    expect(level(0.42)).toBe("0.42");
    expect(level(1.7)).toBe("1");
    expect(level(-1)).toBe("0");
    expect(level(null)).toBeNull();
    expect(level(0.5, 22)).toBeNull();
  });

  it("clips each copy's fill to its own slot", () => {
    const { container } = render(<><NimbleMark size={44} fill={0.2} /><NimbleMark size={44} fill={0.8} /></>);
    const ids = [...container.querySelectorAll("clipPath")].map((clip) => clip.id);
    expect(new Set(ids).size).toBe(2);
    const refs = [...container.querySelectorAll(".mark-fill")].map((fill) => fill.getAttribute("clip-path"));
    expect(refs).toEqual(ids.map((id) => `url(#${id})`));
  });
});
