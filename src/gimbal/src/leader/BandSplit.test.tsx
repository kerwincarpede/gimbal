import { act, fireEvent, render, renderHook, screen } from "@testing-library/react";
import type { CSSProperties } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { BAND, MAP_CHROME, clampBand, fitBand, hasSlack, measuredChrome, useBand } from "./band";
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

  it("does not select text while dragging", () => {
    const { element, splitter } = page(1000);
    splitter.setPointerCapture = () => {};
    const down = fireEvent.pointerDown(splitter, { isPrimary: true, button: 0, clientY: 650, pointerId: 1 });
    expect(down).toBe(false);
    expect(element).toHaveClass("dragging");
    fireEvent.lostPointerCapture(splitter, { pointerId: 1 });
    expect(element).not.toHaveClass("dragging");
  });
});

/** A rectangle `top` pixels down and `height` tall. */
function rect(top: number, height: number) {
  return () => ({ top, height, bottom: top + height, width: 800, left: 0, right: 800, x: 0, y: top, toJSON: () => ({}) });
}

/**
 * Leader Cuts' bands with sizes as a browser would lay them out: a page of
 * `page` pixels, the top band `band` of it, keys `key` pixels on a board of
 * 6 rows, and a map column whose content ends `mapHeight` pixels down.
 */
function Bands({ start, onBand }: { start: number; onBand: (next: number) => void }) {
  return (
    <div className="lc" data-testid="page" style={{ "--band": start } as CSSProperties}>
      <div className="lc-top" data-testid="top">
        <aside className="lc-left"><p data-testid="left-end">Leaders</p></aside>
        <section className="lc-centre">
          <div className="kbmap" style={{ "--rows": 6 } as CSSProperties}>
            <div className="kbfull" data-testid="board" />
          </div>
          <p data-testid="map-end">Hint</p>
        </section>
      </div>
      <BandSplit band={start} onBand={onBand} />
    </div>
  );
}

function bands({ page: pageHeight, band, key, mapEnd, leftEnd = 100 }: { page: number; band: number; key: number; mapEnd: number; leftEnd?: number }) {
  const proto = HTMLElement.prototype.getBoundingClientRect;
  const sizes: Record<string, () => DOMRect> = {
    page: rect(0, pageHeight) as () => DOMRect,
    top: rect(0, band * pageHeight) as () => DOMRect,
    board: rect(60, key * 6) as () => DOMRect,
    "map-end": rect(mapEnd - 20, 20) as () => DOMRect,
    "left-end": rect(leftEnd - 20, 20) as () => DOMRect,
  };
  HTMLElement.prototype.getBoundingClientRect = function (this: HTMLElement) {
    const size = sizes[this.dataset.testid ?? ""];
    return size ? size() : proto.call(this);
  };
  const onBand = vi.fn();
  try {
    render(<Bands start={band} onBand={onBand} />);
  } finally {
    HTMLElement.prototype.getBoundingClientRect = proto;
  }
  return { onBand, page: screen.getByTestId("page") };
}

describe("fitting the band to the page", () => {
  it("shrinks a band whose keys the map's width holds to what it shows", () => {
    // 650px of band, but 50px keys end the map 520px down.
    const { onBand } = bands({ page: 1000, band: 0.65, key: 50, mapEnd: 520 });
    expect(onBand).toHaveBeenCalledWith(0.52);
  });

  it("leaves a band its keys fill alone", () => {
    // (650 - 215) / 6.75 is about 64px: the keys fill the band's height.
    const { onBand, page: element } = bands({ page: 1000, band: 0.65, key: 64, mapEnd: 640 });
    expect(onBand).not.toHaveBeenCalled();
    expect(element.style.getPropertyValue("--map-chrome")).toBe("");
  });

  it("leaves more room around the keys when the map is taller than the band", () => {
    // At 30% the keys are 300 - 215 / 6.75, about 12.6px, but the map ends 360px down.
    const { onBand, page: element } = bands({ page: 1000, band: 0.3, key: 14, mapEnd: 360 });
    expect(onBand).not.toHaveBeenCalled();
    expect(element.style.getPropertyValue("--map-chrome")).toBe(`${measuredChrome(360, 14, 6)}px`);
  });

  it("works out the band, its slack and the room around the keys", () => {
    expect(fitBand(0.65, 520, 1000)).toBe(0.52);
    expect(fitBand(0.5, 520, 1000)).toBe(0.5);
    expect(fitBand(0.65, 100, 1000)).toBe(BAND.min);
    expect(fitBand(0.65, 0, 1000)).toBe(0.65);
    expect(hasSlack(50, 650, 6)).toBe(true);
    expect(hasSlack(64, 650, 6)).toBe(false);
    expect(hasSlack(0, 650, 6)).toBe(false);
    expect(hasSlack(50, 650, 6, 400)).toBe(false);
    expect(MAP_CHROME).toBe(215);
    expect(measuredChrome(360, 14, 6)).toBe(266);
  });
});
