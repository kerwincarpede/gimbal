import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import PanelRow from "./PanelRow";

/** A stand-in ResizeObserver that reports a width to whatever element it watches. */
function fakeResizeObserver() {
  const watched = new Set<Element>();
  let report: (entries: { contentRect: { width: number } }[]) => void = () => {};
  vi.stubGlobal(
    "ResizeObserver",
    class {
      constructor(callback: typeof report) {
        report = callback;
      }
      observe = (element: Element) => watched.add(element);
      disconnect = () => watched.clear();
    },
  );
  return {
    watched,
    resize: (width: number) => act(() => report([{ contentRect: { width } }])),
  };
}

describe("PanelRow", () => {
  beforeEach(() => localStorage.clear());
  afterEach(() => vi.unstubAllGlobals());

  it("keeps the Details column's width limit following the window after folding and unfolding", () => {
    const observer = fakeResizeObserver();
    render(<PanelRow panel="inspector" first={<p>Tree</p>} second={<p>Inspector</p>} />);
    const row = screen.getByText("Tree").parentElement!;
    expect(observer.watched).toEqual(new Set([row]));
    observer.resize(1000);
    expect(screen.getByRole("separator", { name: "Resize inspector" })).toHaveAttribute("aria-valuemax", "500");

    fireEvent.click(screen.getByRole("button", { name: "Hide details" }));
    expect(screen.queryByRole("separator")).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Show details" }));

    // The row keeps the same element across the fold, so the observer still watches it.
    expect(screen.getByText("Tree").parentElement).toBe(row);
    expect(observer.watched).toEqual(new Set([row]));
    observer.resize(1400);
    expect(screen.getByRole("separator", { name: "Resize inspector" })).toHaveAttribute("aria-valuemax", "700");
    observer.resize(700);
    const separator = screen.getByRole("separator", { name: "Resize inspector" });
    expect(separator).toHaveAttribute("aria-valuemax", "350");
    expect(separator).toHaveAttribute("aria-valuenow", "350");
  });

  it("follows a resize made while Details is folded", () => {
    const observer = fakeResizeObserver();
    render(<PanelRow panel="inspector" first={<p>Tree</p>} second={<p>Inspector</p>} />);
    fireEvent.click(screen.getByRole("button", { name: "Hide details" }));
    observer.resize(1200);
    fireEvent.click(screen.getByRole("button", { name: "Show details" }));
    expect(screen.getByRole("separator", { name: "Resize inspector" })).toHaveAttribute("aria-valuemax", "600");
  });
});
