import { fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { Fader, Segmented, Switch } from "./controls";

const options = [
  { value: "one", label: "One" },
  { value: "two", label: "Two" },
  { value: "three", label: "Three", disabled: "Not on this computer." },
] as const;

describe("Segmented", () => {
  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it("checks the chosen option and reports a new choice", () => {
    const onChange = vi.fn();
    render(<Segmented label="Count" options={[...options]} value="one" onChange={onChange} />);
    expect(screen.getByRole("radiogroup", { name: "Count" })).toBeInTheDocument();
    expect(screen.getByRole("radio", { name: "One" })).toHaveAttribute("aria-checked", "true");
    expect(screen.getByRole("radio", { name: "Two" })).toHaveAttribute("aria-checked", "false");
    fireEvent.click(screen.getByRole("radio", { name: "Two" }));
    expect(onChange).toHaveBeenCalledWith("two");
  });

  it("disables an option with its reason as the tooltip", () => {
    render(<Segmented label="Count" options={[...options]} value="one" onChange={() => {}} />);
    const three = screen.getByRole("radio", { name: "Three" });
    expect(three).toBeDisabled();
    expect(three).toHaveAttribute("title", "Not on this computer.");
  });

  it("marks the current page when it is navigation", () => {
    render(<Segmented label="Pages" role="nav" size="sm" full options={[...options]} value="two" onChange={() => {}} />);
    const nav = screen.getByRole("navigation", { name: "Pages" });
    expect(nav).toHaveClass("seg", "sm", "full");
    expect(screen.getByRole("button", { name: "Two" })).toHaveAttribute("aria-current", "page");
    expect(screen.getByRole("button", { name: "One" })).not.toHaveAttribute("aria-current");
  });

  it("places the thumb under a measured button and watches for resizes", () => {
    const observe = vi.fn();
    const disconnect = vi.fn();
    let resize: () => void = () => {};
    vi.stubGlobal(
      "ResizeObserver",
      class {
        constructor(callback: () => void) {
          resize = callback;
        }
        observe = observe;
        disconnect = disconnect;
      },
    );
    const width = vi.spyOn(HTMLElement.prototype, "offsetWidth", "get").mockReturnValue(40);
    vi.spyOn(HTMLElement.prototype, "offsetLeft", "get").mockReturnValue(50);
    const { container, unmount } = render(<Segmented label="Count" options={[...options]} value="two" onChange={() => {}} />);
    const thumb = container.querySelector<HTMLElement>(".seg-thumb");
    expect(thumb?.style.width).toBe("40px");
    expect(thumb?.style.transform).toBe("translateX(47px)");
    expect(observe).toHaveBeenCalled();
    width.mockReturnValue(0);
    resize();
    unmount();
    expect(disconnect).toHaveBeenCalled();
  });

  it("works without ResizeObserver", () => {
    vi.stubGlobal("ResizeObserver", undefined);
    render(<Segmented label="Count" options={[...options]} value="one" onChange={() => {}} />);
    expect(screen.getByRole("radiogroup", { name: "Count" })).toBeInTheDocument();
  });
  it("makes each option a tab of its panel, moved between with the arrow keys", () => {
    const onChange = vi.fn();
    render(<Segmented label="Parts" role="tablist" id="parts" options={[...options]} value="one" onChange={onChange} />);
    const list = screen.getByRole("tablist", { name: "Parts" });
    const one = screen.getByRole("tab", { name: "One" });
    expect(one).toHaveAttribute("aria-selected", "true");
    expect(one).toHaveAttribute("id", "parts-tab-one");
    expect(one).toHaveAttribute("aria-controls", "parts-one");
    expect(one).toHaveAttribute("tabindex", "0");
    expect(screen.getByRole("tab", { name: "Two" })).toHaveAttribute("tabindex", "-1");
    fireEvent.keyDown(list, { key: "ArrowRight" });
    expect(onChange).toHaveBeenLastCalledWith("two");
    expect(screen.getByRole("tab", { name: "Two" })).toHaveFocus();
    // Three is disabled, so going back from One wraps round to Two.
    fireEvent.keyDown(list, { key: "ArrowLeft" });
    expect(onChange).toHaveBeenLastCalledWith("two");
    fireEvent.keyDown(list, { key: "Enter" });
    expect(onChange).toHaveBeenCalledTimes(2);
  });
});

describe("Switch", () => {
  it("flips its state when clicked", () => {
    const onChange = vi.fn();
    const { rerender } = render(<Switch label="Trust" checked={false} onChange={onChange} />);
    const sw = screen.getByRole("switch", { name: "Trust" });
    expect(sw).toHaveAttribute("aria-checked", "false");
    fireEvent.click(sw);
    expect(onChange).toHaveBeenCalledWith(true);
    rerender(<Switch label="Trust" checked onChange={onChange} />);
    fireEvent.click(sw);
    expect(onChange).toHaveBeenLastCalledWith(false);
  });

  it("can be disabled", () => {
    render(<Switch label="Trust" checked={false} onChange={() => {}} disabled />);
    expect(screen.getByRole("switch", { name: "Trust" })).toBeDisabled();
  });
});

describe("Fader", () => {
  it("reads in seconds and reports the new value in milliseconds", () => {
    const onChange = vi.fn();
    const { container } = render(
      <Fader label="Hold for" min={100} max={1000} step={50} value={300} tick={100} major={500} onChange={onChange} />,
    );
    const slider = screen.getByRole("slider", { name: "Hold for" });
    expect(slider).toHaveAttribute("aria-valuetext", "0.3 s");
    expect(screen.getByRole("status")).toHaveTextContent("0.3 s");
    expect(screen.getByText("0.1 s")).toBeInTheDocument();
    expect(screen.getByText("1.0 s")).toBeInTheDocument();
    expect(container.querySelectorAll(".ticks span")).toHaveLength(10);
    expect(container.querySelectorAll(".ticks span.maj")).toHaveLength(2);
    fireEvent.change(slider, { target: { value: "450" } });
    expect(onChange).toHaveBeenCalledWith(450);
  });

  it("can be disabled", () => {
    render(<Fader label="Delay" min={0} max={1000} step={250} value={250} tick={250} major={1000} disabled onChange={() => {}} />);
    const slider = screen.getByRole("slider", { name: "Delay" });
    expect(slider).toBeDisabled();
    expect(slider).toHaveAttribute("aria-valuetext", "0.25 s");
  });
});
