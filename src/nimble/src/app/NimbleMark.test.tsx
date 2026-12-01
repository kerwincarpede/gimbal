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
});
