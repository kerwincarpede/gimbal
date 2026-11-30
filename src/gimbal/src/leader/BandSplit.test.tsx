import { act, fireEvent, render, renderHook, screen } from "@testing-library/react";
import type { CSSProperties } from "react";
import { beforeEach, describe, expect, it } from "vitest";
import { BAND, clampBand, useBand } from "./band";
import BandSplit from "./BandSplit";

/** A page with the splitter and the band it moves. */
function Page() {
  const [band, setBand] = useBand();
  return (
    <div data-testid="page" style={{ "--band": band } as CSSProperties}>
      <BandSplit band={band} onBand={setBand} />
    </div>
  );
}

function page(height = 1000) {
  render(<Page />);
  const element = screen.getByTestId("page");
  element.getBoundingClientRect = () => ({ height, width: 800, top: 0, left: 0, right: 800, bottom: height, x: 0, y: 0, toJSON: () => ({}) });
  return { element, splitter: screen.getByRole("separator", { name: "Resize keyboard map" }) };
}

describe("BandSplit", () => {
  beforeEach(() => localStorage.clear());

  it("starts at 65% and moves with the arrow keys, Home and End, within its limits", () => {
    const { element, splitter } = page();
    expect(splitter).toHaveAttribute("aria-orientation", "horizontal");
    expect(splitter).toHaveAttribute("aria-valuenow", "65");
    expect(element.style.getPropertyValue("--band")).toBe("0.65");
    fireEvent.keyDown(splitter, { key: "ArrowDown" });
    expect(splitter).toHaveAttribute("aria-valuenow", "67");
    fireEvent.keyDown(splitter, { key: "ArrowUp", shiftKey: true });
    expect(splitter).toHaveAttribute("aria-valuenow", "59");
    fireEvent.keyDown(splitter, { key: "Home" });
    expect(splitter).toHaveAttribute("aria-valuenow", "30");
    fireEvent.keyDown(splitter, { key: "ArrowUp" });
    expect(splitter).toHaveAttribute("aria-valuenow", "30");
    fireEvent.keyDown(splitter, { key: "End" });
    expect(splitter).toHaveAttribute("aria-valuenow", "85");
    fireEvent.keyDown(splitter, { key: "x" });
    expect(splitter).toHaveAttribute("aria-valuenow", "85");
  });

  it("follows a drag down the page and resets on a double-click", () => {
    const { splitter } = page(1000);
    splitter.setPointerCapture = () => {};
    fireEvent.pointerDown(splitter, { isPrimary: true, button: 0, clientY: 650, pointerId: 1 });
    fireEvent.pointerMove(splitter, { clientY: 750, pointerId: 1 });
    expect(splitter).toHaveAttribute("aria-valuenow", "75");
    fireEvent.pointerMove(splitter, { clientY: 990, pointerId: 1 });
    expect(splitter).toHaveAttribute("aria-valuenow", "85");
    fireEvent.lostPointerCapture(splitter, { pointerId: 1 });
    fireEvent.pointerMove(splitter, { clientY: 300, pointerId: 1 });
    expect(splitter).toHaveAttribute("aria-valuenow", "85");
    fireEvent.doubleClick(splitter);
    expect(splitter).toHaveAttribute("aria-valuenow", "65");
  });

  it("ignores a secondary button and a page with no height", () => {
    const { splitter } = page(0);
    splitter.setPointerCapture = () => {};
    fireEvent.pointerDown(splitter, { isPrimary: true, button: 0, clientY: 10, pointerId: 1 });
    fireEvent.pointerMove(splitter, { clientY: 500, pointerId: 1 });
    fireEvent.pointerDown(splitter, { isPrimary: true, button: 2, clientY: 10, pointerId: 2 });
    fireEvent.pointerMove(splitter, { clientY: 500, pointerId: 2 });
    expect(splitter).toHaveAttribute("aria-valuenow", "65");
  });

  it("remembers the band on this computer", () => {
    const { splitter } = page();
    fireEvent.keyDown(splitter, { key: "End" });
    expect(localStorage.getItem("gimbal.leaderCuts.mapHeight")).toBe("0.85");
    const { result } = renderHook(() => useBand());
    expect(result.current[0]).toBe(0.85);
    act(() => result.current[1](2));
    expect(result.current[0]).toBe(BAND.max);
  });

  it("starts at the default for a stored value it cannot read, and clamps odd ones", () => {
    localStorage.setItem("gimbal.leaderCuts.mapHeight", "tall");
    const { result } = renderHook(() => useBand());
    expect(result.current[0]).toBe(BAND.initial);
    expect(clampBand(0.1)).toBe(BAND.min);
    expect(clampBand(0.456)).toBe(0.46);
    expect(clampBand(Number.NaN)).toBe(BAND.initial);
  });
});
