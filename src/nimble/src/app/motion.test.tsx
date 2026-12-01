import { render, renderHook } from "@testing-library/react";
import { useRef } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { reducedMotion, useFlip } from "./motion";

function List({ order }: { order: string[] }) {
  const ref = useRef<HTMLUListElement>(null);
  useFlip(ref, order.join());
  return (
    <ul ref={ref}>
      {order.map((k) => (
        <li key={k} data-k={k}>{k}</li>
      ))}
    </ul>
  );
}

function rect(top: number): DOMRect {
  return { top, left: 0, right: 0, bottom: 0, width: 0, height: 0, x: 0, y: top, toJSON: () => ({}) };
}

function matchMedia(matches: boolean) {
  return vi.fn().mockReturnValue({ matches });
}

describe("reducedMotion", () => {
  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it("is false without matchMedia", () => {
    vi.stubGlobal("matchMedia", undefined);
    expect(reducedMotion()).toBe(false);
  });

  it("follows the system setting", () => {
    vi.stubGlobal("matchMedia", matchMedia(true));
    expect(reducedMotion()).toBe(true);
    vi.stubGlobal("matchMedia", matchMedia(false));
    expect(reducedMotion()).toBe(false);
  });
});

describe("useFlip", () => {
  const original = Element.prototype.animate;
  afterEach(() => {
    vi.unstubAllGlobals();
    Element.prototype.animate = original;
  });

  it("does not throw in jsdom, with or without a container", () => {
    const { rerender } = render(<List order={["a", "b"]} />);
    expect(() => rerender(<List order={["b", "a"]} />)).not.toThrow();
    expect(() => renderHook(() => useFlip({ current: null }, 1))).not.toThrow();
  });

  it("glides rows that moved from their old place", () => {
    vi.stubGlobal("matchMedia", matchMedia(false));
    const animate = vi.fn();
    Element.prototype.animate = animate;
    const tops: Record<string, number> = { a: 0, b: 20, c: 40 };
    vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
      return rect(tops[(this as HTMLElement).dataset.k ?? ""] ?? 0);
    });
    const { rerender } = render(<List order={["a", "b", "c"]} />);
    expect(animate).not.toHaveBeenCalled();
    tops.a = 20;
    tops.b = 0;
    rerender(<List order={["b", "a", "c", "d"]} />);
    expect(animate).toHaveBeenCalledTimes(2);
    expect(animate.mock.calls[0][0]).toEqual([{ transform: "translate(0px, 20px)" }, { transform: "none" }]);
  });

  it("does not animate when the user asked for less motion", () => {
    vi.stubGlobal("matchMedia", matchMedia(true));
    const animate = vi.fn();
    Element.prototype.animate = animate;
    const { rerender } = render(<List order={["a", "b"]} />);
    rerender(<List order={["b", "a"]} />);
    expect(animate).not.toHaveBeenCalled();
  });
});
