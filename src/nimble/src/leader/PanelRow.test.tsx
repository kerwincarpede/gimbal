import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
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

  it("centres the Details divider responsively by default, even on wide windows, without writing storage", () => {
    const observer = fakeResizeObserver();
    render(<PanelRow panel="inspector" first={<p>Tree</p>} second={<p>Inspector</p>} />);
    const row = screen.getByText("Tree").parentElement!;
    expect(row.style.getPropertyValue("--panel-width")).toBe("minmax(0, 1fr)");
    expect(localStorage.getItem("nimble.leaderCuts.inspectorWidth")).toBeNull();
    expect(localStorage.getItem("nimble.leaderCuts.inspectorWidthCustom")).toBeNull();

    observer.resize(1000);
    const separator = screen.getByRole("separator", { name: "Resize inspector" });
    expect(separator).toHaveAttribute("aria-valuenow", "495");
    expect(separator).toHaveAttribute("aria-valuemax", "711");

    // Wide windows stay at a responsive half width rather than capping at the legacy 800px.
    observer.resize(2000);
    expect(separator).toHaveAttribute("aria-valuenow", "995");
    expect(separator).toHaveAttribute("aria-valuemax", "1711");
    expect(row.style.getPropertyValue("--panel-width")).toBe("minmax(0, 1fr)");
  });

  it("keeps Details at its minimum on narrow rows instead of halving below it", () => {
    const observer = fakeResizeObserver();
    render(<PanelRow panel="inspector" first={<p>Tree</p>} second={<p>Inspector</p>} />);
    const row = screen.getByText("Tree").parentElement!;
    observer.resize(500);
    const separator = screen.getByRole("separator", { name: "Resize inspector" });
    expect(separator).toHaveAttribute("aria-valuenow", "280");
    expect(row.style.getPropertyValue("--panel-width")).toBe("280px");

    // A keyboard step that narrows Details cannot widen it past the rendered minimum.
    fireEvent.keyDown(separator, { key: "ArrowRight" });
    expect(separator).toHaveAttribute("aria-valuenow", "280");
    expect(row.style.getPropertyValue("--panel-width")).toBe("280px");
    fireEvent.keyDown(separator, { key: "Home" });
    expect(row.style.getPropertyValue("--panel-width")).toBe("280px");
  });

  it("returns to an equal split once a narrow row widens again", () => {
    const observer = fakeResizeObserver();
    render(<PanelRow panel="inspector" first={<p>Tree</p>} second={<p>Inspector</p>} />);
    const row = screen.getByText("Tree").parentElement!;
    observer.resize(500);
    expect(row.style.getPropertyValue("--panel-width")).toBe("280px");
    observer.resize(600);
    expect(row.style.getPropertyValue("--panel-width")).toBe("minmax(0, 1fr)");
    expect(screen.getByRole("separator", { name: "Resize inspector" })).toHaveAttribute("aria-valuenow", "295");
  });

  it("treats an unmarked legacy 460px width as the old default, while keeping other valid legacy widths", () => {
    const observer = fakeResizeObserver();
    localStorage.setItem("nimble.leaderCuts.inspectorWidth", "460");
    render(<PanelRow panel="inspector" first={<p>Tree</p>} second={<p>Inspector</p>} />);
    observer.resize(1200);
    expect(screen.getByText("Tree").parentElement!.style.getPropertyValue("--panel-width")).toBe("minmax(0, 1fr)");
    expect(screen.getByRole("separator", { name: "Resize inspector" })).toHaveAttribute("aria-valuenow", "595");
    cleanup();

    localStorage.setItem("nimble.leaderCuts.inspectorWidth", "380");
    render(<PanelRow panel="inspector" first={<p>Tree</p>} second={<p>Inspector</p>} />);
    observer.resize(1200);
    expect(screen.getByText("Tree").parentElement!.style.getPropertyValue("--panel-width")).toBe("380px");
    expect(screen.getByRole("separator", { name: "Resize inspector" })).toHaveAttribute("aria-valuenow", "380");
    cleanup();

    // Out-of-range unmarked legacy widths fall back to the centred default.
    localStorage.setItem("nimble.leaderCuts.inspectorWidth", "950");
    render(<PanelRow panel="inspector" first={<p>Tree</p>} second={<p>Inspector</p>} />);
    observer.resize(1200);
    expect(screen.getByText("Tree").parentElement!.style.getPropertyValue("--panel-width")).toBe("minmax(0, 1fr)");
  });

  it("marks intentional resizes separately, including an explicit 460px, and resets to centred without changing fold state", () => {
    const observer = fakeResizeObserver();
    render(<PanelRow panel="inspector" first={<p>Tree</p>} second={<p>Inspector</p>} />);
    observer.resize(1000);
    const separator = screen.getByRole("separator", { name: "Resize inspector" });
    // Drag from centred 495px to 460px (+35px right narrows inspector by 35px).
    separator.setPointerCapture = vi.fn();
    fireEvent.pointerDown(separator, { isPrimary: true, button: 0, pointerId: 1, clientX: 500 });
    fireEvent.pointerMove(separator, { pointerId: 1, clientX: 535 });
    fireEvent.lostPointerCapture(separator);
    expect(separator).toHaveAttribute("aria-valuenow", "460");
    expect(localStorage.getItem("nimble.leaderCuts.inspectorWidth")).toBe("460");
    expect(localStorage.getItem("nimble.leaderCuts.inspectorWidthCustom")).toBe("true");
    cleanup();

    // Explicit 460px survives reload because it is marked custom.
    render(<PanelRow panel="inspector" first={<p>Tree</p>} second={<p>Inspector</p>} />);
    observer.resize(1200);
    const reloaded = screen.getByRole("separator", { name: "Resize inspector" });
    expect(reloaded).toHaveAttribute("aria-valuenow", "460");
    expect(screen.getByText("Tree").parentElement!.style.getPropertyValue("--panel-width")).toBe("460px");

    // Double-click resets to responsive half width and keeps Details open.
    fireEvent.doubleClick(reloaded);
    expect(reloaded).toHaveAttribute("aria-valuenow", "595");
    expect(screen.getByText("Tree").parentElement!.style.getPropertyValue("--panel-width")).toBe("minmax(0, 1fr)");
    expect(localStorage.getItem("nimble.leaderCuts.inspectorWidth")).toBeNull();
    expect(localStorage.getItem("nimble.leaderCuts.inspectorWidthCustom")).toBeNull();
    expect(screen.getByRole("button", { name: "Hide details" })).toBeInTheDocument();
    expect(localStorage.getItem("nimble.leaderCuts.inspectorFolded")).toBeNull();
  });

  it("keeps the Details column's width limit following the window after folding and unfolding", () => {
    const observer = fakeResizeObserver();
    localStorage.setItem("nimble.leaderCuts.inspectorWidth", "600");
    render(<PanelRow panel="inspector" first={<p>Tree</p>} second={<p>Inspector</p>} />);
    const row = screen.getByText("Tree").parentElement!;
    expect(observer.watched).toEqual(new Set([row]));
    observer.resize(1000);
    expect(screen.getByRole("separator", { name: "Resize inspector" })).toHaveAttribute("aria-valuemax", "711");
    expect(screen.getByRole("separator", { name: "Resize inspector" })).toHaveAttribute("aria-valuenow", "600");

    fireEvent.click(screen.getByRole("button", { name: "Hide details" }));
    expect(screen.queryByRole("separator")).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Show details" }));

    // The row keeps the same element across the fold, so the observer still watches it.
    expect(screen.getByText("Tree").parentElement).toBe(row);
    expect(observer.watched).toEqual(new Set([row]));
    observer.resize(1400);
    expect(screen.getByRole("separator", { name: "Resize inspector" })).toHaveAttribute("aria-valuemax", "1111");
    // Narrowing clamps the rendered width while keeping the stored preference intact.
    observer.resize(700);
    const separator = screen.getByRole("separator", { name: "Resize inspector" });
    expect(separator).toHaveAttribute("aria-valuemax", "411");
    expect(separator).toHaveAttribute("aria-valuenow", "411");
  });

  it("follows a resize made while Details is folded", () => {
    const observer = fakeResizeObserver();
    render(<PanelRow panel="inspector" first={<p>Tree</p>} second={<p>Inspector</p>} />);
    fireEvent.click(screen.getByRole("button", { name: "Hide details" }));
    observer.resize(1200);
    fireEvent.click(screen.getByRole("button", { name: "Show details" }));
    const separator = screen.getByRole("separator", { name: "Resize inspector" });
    expect(separator).toHaveAttribute("aria-valuemax", "911");
    expect(separator).toHaveAttribute("aria-valuenow", "595");
  });

  it("moves the Workspaces list's old Leader Cuts keys to its own once", () => {
    fakeResizeObserver();
    localStorage.setItem("nimble.leaderCuts.workspacesWidth", "320");
    localStorage.setItem("nimble.leaderCuts.workspacesFolded", "false");
    const { unmount } = render(<PanelRow panel="workspaces" first={(fold) => <div>List {fold}</div>} second={<p>Inspector</p>} />);
    expect(screen.getByRole("separator", { name: "Resize Workspaces" })).toHaveAttribute("aria-valuenow", "320");
    expect(localStorage.getItem("nimble.workspaces.listWidth")).toBe("320");
    expect(localStorage.getItem("nimble.workspaces.listFolded")).toBe("false");
    expect(localStorage.getItem("nimble.leaderCuts.workspacesWidth")).toBeNull();
    expect(localStorage.getItem("nimble.leaderCuts.workspacesFolded")).toBeNull();
    unmount();

    // A width saved under the new key wins over a stale old one.
    localStorage.setItem("nimble.leaderCuts.workspacesWidth", "500");
    render(<PanelRow panel="workspaces" first={(fold) => <div>List {fold}</div>} second={<p>Inspector</p>} />);
    expect(screen.getByRole("separator", { name: "Resize Workspaces" })).toHaveAttribute("aria-valuenow", "320");
    expect(localStorage.getItem("nimble.leaderCuts.workspacesWidth")).toBeNull();
  });
});
