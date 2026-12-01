import { act, fireEvent, render, renderHook, screen } from "@testing-library/react";
import { type CSSProperties } from "react";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { BAND, clampBand, measuredChrome, useBand, widthKey } from "./band";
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
  return { element, splitter: screen.getByLabelText("Resize keyboard map") };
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
    const { element, splitter } = page(1000);
    splitter.setPointerCapture = () => {};
    fireEvent.pointerDown(splitter, { isPrimary: true, button: 0, clientY: 650, pointerId: 1 });
    fireEvent.pointerMove(splitter, { clientY: 750, pointerId: 1 });
    expect(splitter).toHaveAttribute("aria-valuenow", "75");
    // A drag is not held to whole percents: the band ends under the pointer.
    fireEvent.pointerMove(splitter, { clientY: 733, pointerId: 1 });
    expect(element.style.getPropertyValue("--band")).toBe("0.733");
    expect(localStorage.getItem("nimble.leaderCuts.mapHeight")).toBe("0.733");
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
    expect(localStorage.getItem("nimble.leaderCuts.mapHeight")).toBe("0.85");
    const { result } = renderHook(() => useBand());
    expect(result.current[0]).toBe(0.85);
    act(() => result.current[1](2));
    expect(result.current[0]).toBe(BAND.max);
  });

  it("starts at the default for a stored value it cannot read, and clamps odd ones", () => {
    localStorage.setItem("nimble.leaderCuts.mapHeight", "tall");
    const { result } = renderHook(() => useBand());
    expect(result.current[0]).toBe(BAND.initial);
    expect(clampBand(0.1)).toBe(BAND.min);
    expect(clampBand(0.4567)).toBe(0.457);
    expect(clampBand(Number.NaN)).toBe(BAND.initial);
  });

  it("does not select text while dragging", () => {
    const { element, splitter } = page(1000);
    splitter.setPointerCapture = () => {};
    const down = fireEvent.pointerDown(splitter, { isPrimary: true, button: 0, clientY: 650, pointerId: 1 });
    expect(down).toBe(false);
    expect(element).toHaveClass("dragging");
    // Holding back the selection must not stop the splitter taking focus, so the arrow keys work after a click.
    expect(splitter).toHaveFocus();
    fireEvent.keyDown(document.activeElement ?? document.body, { key: "ArrowDown" });
    expect(splitter).toHaveAttribute("aria-valuenow", "67");
    fireEvent.lostPointerCapture(splitter, { pointerId: 1 });
    expect(element).not.toHaveClass("dragging");
  });
});

/** A rectangle `top` pixels down, `height` tall and `width` wide. */
function rect(top: number, height: number, width = 800): DOMRect {
  return { top, height, bottom: top + height, width, left: 0, right: width, x: 0, y: top, toJSON: () => ({}) };
}

/** Leader Cuts' bands as LeaderPage lays them out: the Leaders column and the map side by side in the band the user set. */
function Bands() {
  const [band, setBand] = useBand();
  return (
    <div className="lc" data-testid="page" style={{ "--band": band } as CSSProperties}>
      <div className="lc-top" data-testid="top">
        <aside className="lc-left" data-testid="left">Leaders</aside>
        <section className="lc-centre">
          <div className="kbwrap" data-testid="wrap">
            <div className="kbmap" style={{ "--rows": 6, "--cols": 15 } as CSSProperties}>
              <div className="kbfull" data-testid="board" />
            </div>
          </div>
          <p data-testid="map-end">Hint</p>
        </section>
      </div>
      <BandSplit band={band} onBand={setBand} />
    </div>
  );
}

const realRect = HTMLElement.prototype.getBoundingClientRect;

/**
 * Lays the bands out on a page 1000px tall with a band 650px tall: the map
 * `width` wide (15 keys, so 788px allows 50px keys), keys `key` pixels, the
 * map column ending `mapEnd` pixels down, and the Leaders column 900px tall.
 */
function bands({ width, key, mapEnd }: { width: number; key: number; mapEnd: number }) {
  const sizes: Record<string, DOMRect> = {
    page: rect(0, 1000),
    top: rect(0, 650),
    left: rect(0, 900, 300),
    wrap: rect(40, 400, width),
    board: rect(60, key * 6),
    "map-end": rect(mapEnd - 20, 20),
  };
  HTMLElement.prototype.getBoundingClientRect = function (this: HTMLElement) {
    return sizes[this.dataset.testid ?? ""] ?? realRect.call(this);
  };
  render(<Bands />);
  return { page: screen.getByTestId("page"), splitter: screen.getByLabelText("Resize keyboard map") };
}

describe("sizing the keys to the band", () => {
  beforeEach(() => localStorage.clear());
  afterEach(() => {
    HTMLElement.prototype.getBoundingClientRect = realRect;
    document.head.querySelector("style[data-test]")?.remove();
  });

  it("keeps the band the user set when the map's width holds the keys and a tall Leaders column fills it", () => {
    localStorage.setItem("nimble.leaderCuts.mapHeight", "0.8");
    // 50px keys are as wide as 788px allows, and the map ends at 553px: the rest of the band stays empty.
    const { page: element, splitter } = bands({ width: 788, key: 50, mapEnd: 553 });
    expect(element.style.getPropertyValue("--band")).toBe("0.8");
    expect(splitter).toHaveAttribute("aria-valuenow", "80");
    expect(element.style.getPropertyValue("--map-chrome")).toBe("");
    fireEvent.keyDown(splitter, { key: "End" });
    expect(element.style.getPropertyValue("--band")).toBe("0.85");
    expect(localStorage.getItem("nimble.leaderCuts.mapHeight")).toBe("0.85");
    // A drag follows the cursor from the band as set.
    splitter.setPointerCapture = () => {};
    fireEvent.pointerDown(splitter, { isPrimary: true, button: 0, clientY: 850, pointerId: 1 });
    fireEvent.pointerMove(splitter, { clientY: 700, pointerId: 1 });
    expect(splitter).toHaveAttribute("aria-valuenow", "70");
    expect(localStorage.getItem("nimble.leaderCuts.mapHeight")).toBe("0.7");
  });

  it("leaves more room around the keys when the map is taller than the band", () => {
    // 20px keys are well under what the width allows, yet the map ends below the 650px band.
    const { page: element } = bands({ width: 788, key: 20, mapEnd: 700 });
    expect(element.style.getPropertyValue("--map-chrome")).toBe(`${measuredChrome(700, 20, 6)}px`);
    expect(element.style.getPropertyValue("--band")).toBe("0.65");
  });

  it("gives the keys back room the map does not use when its height limits them", () => {
    const { page: element } = bands({ width: 788, key: 20, mapEnd: 300 });
    expect(element.style.getPropertyValue("--map-chrome")).toBe(`${measuredChrome(300, 20, 6)}px`);
  });

  it("leaves the keys alone when the map ends at the band's bottom", () => {
    const { page: element } = bands({ width: 788, key: 20, mapEnd: 650 });
    expect(element.style.getPropertyValue("--map-chrome")).toBe("");
  });

  it("does not size the keys in a stacked layout, which has no splitter", () => {
    const style = document.createElement("style");
    style.dataset.test = "";
    style.textContent = ".lc-split { display: none; }";
    document.head.append(style);
    localStorage.setItem("nimble.leaderCuts.mapHeight", "0.8");
    const { page: element } = bands({ width: 788, key: 20, mapEnd: 700 });
    expect(element.style.getPropertyValue("--map-chrome")).toBe("");
    expect(element.style.getPropertyValue("--band")).toBe("0.8");
    expect(localStorage.getItem("nimble.leaderCuts.mapHeight")).toBe("0.8");
  });

  it("works out the widest keys and the room around them", () => {
    expect(widthKey(788, 15)).toBe(50);
    expect(widthKey(200, 15)).toBe(38);
    expect(widthKey(5000, 15)).toBe(76);
    expect(measuredChrome(360, 14, 6)).toBe(266);
  });
});
