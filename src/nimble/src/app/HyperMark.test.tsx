import { render } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import HyperMark from "./HyperMark";

describe("HyperMark", () => {
  it("is decorative and drawn at the requested size", () => {
    const { container } = render(<HyperMark size={14} />);
    const svg = container.querySelector("svg");
    expect(svg).toHaveAttribute("aria-hidden", "true");
    expect(svg).toHaveAttribute("focusable", "false");
    expect(svg).toHaveAttribute("width", "14");
    expect(svg).toHaveAttribute("height", "14");
    expect(container.querySelector("radialGradient, filter")).toBeNull();
  });

  it("gives each copy its own gradients, so hiding one never blanks another", () => {
    const { container } = render(<><HyperMark size={12} /><HyperMark size={24} /></>);
    const ids = [...container.querySelectorAll("linearGradient, radialGradient")].map((g) => g.id);
    expect(new Set(ids).size).toBe(2);
    for (const svg of container.querySelectorAll("svg")) {
      const own = [...svg.querySelectorAll("linearGradient, radialGradient")].map((g) => g.id);
      const refs = [...svg.querySelectorAll("path")].map((p) => /^url\(#(.+)\)$/.exec(p.getAttribute("fill") ?? "")?.[1]);
      expect(refs).toEqual(own);
    }
  });
});
