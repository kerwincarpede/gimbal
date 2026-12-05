import { act, fireEvent, render, renderHook, screen } from "@testing-library/react";
import { type CSSProperties } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { BAND, clampBand, fittedBand, measuredChrome, useBand, widthKey } from "./band";
import BandSplit from "./BandSplit";

function Page() {
  const band = useBand();
  return (
    <div data-testid="page" style={{ "--band": band.value } as CSSProperties}>
      <BandSplit band={band} />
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
    expect(localStorage.getItem("nimble.leaderCuts.mapHeight")).toBeNull();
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
    expect(result.current.value).toBe(0.85);
    expect(result.current.manual).toBe(true);
    act(() => result.current.set(2));
    expect(result.current.value).toBe(BAND.max);
    act(() => result.current.fit(0.5));
    expect(result.current.value).toBe(BAND.max);
    act(() => result.current.reset());
    expect(result.current).toMatchObject({ value: 0.5, manual: false });
    expect(localStorage.getItem("nimble.leaderCuts.mapHeight")).toBeNull();
  });

  it("fits a band saved at exactly the old default, and keeps any other", () => {
    localStorage.setItem("nimble.leaderCuts.mapHeight", "0.65");
    const fitted = renderHook(() => useBand());
    expect(fitted.result.current.manual).toBe(false);
    expect(localStorage.getItem("nimble.leaderCuts.mapHeight")).toBeNull();
    act(() => fitted.result.current.fit(0.55));
    expect(fitted.result.current.value).toBe(0.55);
    localStorage.setItem("nimble.leaderCuts.mapHeight", "0.651");
    const kept = renderHook(() => useBand());
    expect(kept.result.current).toMatchObject({ value: 0.651, manual: true });
    expect(localStorage.getItem("nimble.leaderCuts.mapHeight")).toBe("0.651");
  });

  it("starts at the default for a stored value it cannot read, and clamps odd ones", () => {
    localStorage.setItem("nimble.leaderCuts.mapHeight", "tall");
    const { result } = renderHook(() => useBand());
    expect(result.current.value).toBe(BAND.initial);
    expect(result.current.manual).toBe(false);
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
    expect(splitter).toHaveFocus();
    fireEvent.keyDown(document.activeElement ?? document.body, { key: "ArrowDown" });
    expect(splitter).toHaveAttribute("aria-valuenow", "67");
    fireEvent.lostPointerCapture(splitter, { pointerId: 1 });
    expect(element).not.toHaveClass("dragging");
  });
});

function rect(top: number, height: number, width = 800): DOMRect {
  return { top, height, bottom: top + height, width, left: 0, right: width, x: 0, y: top, toJSON: () => ({}) };
}

function Bands({ border = false }: { border?: boolean }) {
  const band = useBand();
  return (
    <div className="lc" data-testid="page" style={{ "--band": band.value } as CSSProperties}>
      <div className="lc-top" data-testid="top" style={border ? { borderBottom: "1px solid" } : undefined}>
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
      <BandSplit band={band} />
    </div>
  );
}

const realRect = HTMLElement.prototype.getBoundingClientRect;

function bands({ width, key, mapEnd, height = 1000, border = false }: { width: number; key: number; mapEnd: number; height?: number; border?: boolean }) {
  const sizes: Record<string, DOMRect> = {
    page: rect(0, height),
    top: rect(0, 650),
    left: rect(0, 900, 300),
    wrap: rect(40, 400, width),
    board: rect(60, key * 6),
    "map-end": rect(mapEnd - 20, 20),
  };
  HTMLElement.prototype.getBoundingClientRect = function (this: HTMLElement) {
    return sizes[this.dataset.testid ?? ""] ?? realRect.call(this);
  };
  render(<Bands border={border} />);
  return { sizes, page: screen.getByTestId("page"), splitter: screen.getByLabelText("Resize keyboard map") };
}

function fakeResizeObserver() {
  const callbacks = new Set<() => void>();
  const watched = new Set<Element>();
  vi.stubGlobal(
    "ResizeObserver",
    class {
      callback: () => void;
      constructor(callback: () => void) {
        this.callback = callback;
      }
      observe = (element: Element) => {
        watched.add(element);
        callbacks.add(this.callback);
      };
      disconnect = () => {
        callbacks.delete(this.callback);
        watched.clear();
      };
    },
  );
  return { watched, resize: () => act(() => callbacks.forEach((callback) => callback())) };
}

describe("sizing the keys to the band", () => {
  beforeEach(() => localStorage.clear());
  afterEach(() => {
    vi.unstubAllGlobals();
    HTMLElement.prototype.getBoundingClientRect = realRect;
    document.head.querySelector("style[data-test]")?.remove();
  });

  it("keeps the band the user set when the map's width holds the keys and a tall Leaders column fills it", () => {
    localStorage.setItem("nimble.leaderCuts.mapHeight", "0.8");
    const { page: element, splitter } = bands({ width: 788, key: 50, mapEnd: 553 });
    expect(element.style.getPropertyValue("--band")).toBe("0.8");
    expect(splitter).toHaveAttribute("aria-valuenow", "80");
    expect(element.style.getPropertyValue("--map-chrome")).toBe("");
    fireEvent.keyDown(splitter, { key: "End" });
    expect(element.style.getPropertyValue("--band")).toBe("0.85");
    expect(localStorage.getItem("nimble.leaderCuts.mapHeight")).toBe("0.85");
    splitter.setPointerCapture = () => {};
    fireEvent.pointerDown(splitter, { isPrimary: true, button: 0, clientY: 850, pointerId: 1 });
    fireEvent.pointerMove(splitter, { clientY: 700, pointerId: 1 });
    expect(splitter).toHaveAttribute("aria-valuenow", "70");
    expect(localStorage.getItem("nimble.leaderCuts.mapHeight")).toBe("0.7");
  });

  it("leaves more room around the keys when the map is taller than the band the user set", () => {
    localStorage.setItem("nimble.leaderCuts.mapHeight", "0.7");
    const { page: element } = bands({ width: 788, key: 20, mapEnd: 700 });
    expect(element.style.getPropertyValue("--map-chrome")).toBe(`${measuredChrome(700, 20, 6)}px`);
    expect(element.style.getPropertyValue("--band")).toBe("0.7");
  });

  it("gives the keys back room the map does not use when the band the user set limits them", () => {
    localStorage.setItem("nimble.leaderCuts.mapHeight", "0.7");
    const { page: element } = bands({ width: 788, key: 20, mapEnd: 300 });
    expect(element.style.getPropertyValue("--map-chrome")).toBe(`${measuredChrome(300, 20, 6)}px`);
  });

  it("leaves the keys alone when the map ends at the bottom of the band the user set", () => {
    localStorage.setItem("nimble.leaderCuts.mapHeight", "0.7");
    const { page: element } = bands({ width: 788, key: 20, mapEnd: 650 });
    expect(element.style.getPropertyValue("--map-chrome")).toBe("");
  });

  it("raises a band nobody has moved as far as the map's width-limited keys allow", () => {
    const { page: element, splitter } = bands({ width: 788, key: 50, mapEnd: 553 });
    expect(element.style.getPropertyValue("--map-chrome")).toBe("216px");
    expect(element.style.getPropertyValue("--band")).toBe("0.554");
    expect(splitter).toHaveAttribute("aria-valuenow", "55");
    expect(localStorage.getItem("nimble.leaderCuts.mapHeight")).toBeNull();
  });

  it("leaves the map's column room for the band's own border", () => {
    const { page: element } = bands({ width: 788, key: 50, mapEnd: 553.4, border: true });
    expect(element.style.getPropertyValue("--map-chrome")).toBe("216px");
    expect(element.style.getPropertyValue("--band")).toBe("0.555");
  });

  it("fits a band saved at exactly the old default like one nobody has moved", () => {
    localStorage.setItem("nimble.leaderCuts.mapHeight", "0.65");
    const { page: element } = bands({ width: 788, key: 50, mapEnd: 553 });
    expect(element.style.getPropertyValue("--band")).toBe("0.554");
    expect(localStorage.getItem("nimble.leaderCuts.mapHeight")).toBeNull();
  });

  it("fits the band again as the window or the map changes, but not one the user set", () => {
    const observer = fakeResizeObserver();
    const { sizes, page: element, splitter } = bands({ width: 788, key: 50, mapEnd: 553 });
    expect([...observer.watched]).toContain(element);
    expect([...observer.watched]).toContain(screen.getByTestId("map-end"));
    expect(element.style.getPropertyValue("--band")).toBe("0.554");
    sizes.page = rect(0, 800);
    observer.resize();
    expect(element.style.getPropertyValue("--band")).toBe("0.65");
    sizes.page = rect(0, 1000);
    sizes["map-end"] = rect(573, 20);
    observer.resize();
    expect(element.style.getPropertyValue("--map-chrome")).toBe("256px");
    expect(element.style.getPropertyValue("--band")).toBe("0.594");
    fireEvent.keyDown(splitter, { key: "ArrowUp" });
    expect(element.style.getPropertyValue("--band")).toBe("0.574");
    sizes.page = rect(0, 1200);
    observer.resize();
    expect(element.style.getPropertyValue("--band")).toBe("0.574");
    expect(localStorage.getItem("nimble.leaderCuts.mapHeight")).toBe("0.574");
    fireEvent.doubleClick(splitter);
    expect(localStorage.getItem("nimble.leaderCuts.mapHeight")).toBeNull();
    expect(element.style.getPropertyValue("--band")).toBe(String(fittedBand({ height: 1200, width: 788, rows: 6, cols: 15, chrome: 256 })));
  });

  it("keeps a band nobody has moved at 65% when the map's height limits its keys", () => {
    const { page: element } = bands({ width: 788, key: 30, mapEnd: 400, height: 500 });
    expect(element.style.getPropertyValue("--band")).toBe("0.65");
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

  it("does not fit a band nobody has moved in a stacked layout", () => {
    const style = document.createElement("style");
    style.dataset.test = "";
    style.textContent = ".lc-split { display: none; }";
    document.head.append(style);
    const { page: element } = bands({ width: 788, key: 50, mapEnd: 553 });
    expect(element.style.getPropertyValue("--band")).toBe("0.65");
    expect(element.style.getPropertyValue("--map-chrome")).toBe("");
  });

  it("works out the widest keys and the room around them", () => {
    expect(widthKey(788, 15)).toBe(50);
    expect(widthKey(200, 15)).toBe(38);
    expect(widthKey(5000, 15)).toBe(76);
    expect(measuredChrome(360, 14, 6)).toBe(266);
    expect(widthKey(1000, 15)).toBeCloseTo((1000 - 52 - 140) / 15);
    expect(widthKey(4000, 15)).toBe(76);
  });

  it("fits the band to the keys the old default gave", () => {
    const map = { width: 788, rows: 6, cols: 15, chrome: 200 };
    expect(fittedBand({ ...map, height: 1000 })).toBe(0.538);
    expect(fittedBand({ ...map, height: 700 })).toBe(BAND.initial);
    expect(fittedBand({ ...map, height: 300 })).toBe(BAND.initial);
    expect(fittedBand({ ...map, height: 3000 })).toBe(BAND.min);
    expect(fittedBand({ ...map, width: 1000, height: 1000 })).toBe(Math.ceil(((1000 - 52 - 140) / 15) * 6.75 + 200) / 1000);
    expect(fittedBand({ ...map, height: 0 })).toBe(BAND.initial);
    expect(fittedBand({ ...map, height: 1000, border: 1 })).toBe(0.539);
  });
});
