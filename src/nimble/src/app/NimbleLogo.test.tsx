import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import NimbleLogo from "./NimbleLogo";

describe("NimbleLogo", () => {
  it("reads as one image named Nimble", () => {
    render(<NimbleLogo />);
    const logo = screen.getByRole("img", { name: "Nimble" });
    expect(logo).toHaveTextContent("nımble");
    expect(logo.querySelector(".logo-word")).toHaveAttribute("aria-hidden", "true");
  });

  it("sizes the wordmark from the mark", () => {
    render(<NimbleLogo size={64} />);
    expect(screen.getByRole("img", { name: "Nimble" }).style.getPropertyValue("--logo")).toBe("64px");
    expect(screen.getByRole("img", { name: "Nimble" }).querySelector("svg")).toHaveAttribute("width", "64");
  });

  it("lands the mark and the tittle together", () => {
    const { container, rerender } = render(<NimbleLogo cue={0} />);
    expect(container.querySelector(".logo-word")).not.toHaveClass("land");
    expect(container.querySelector("svg")).not.toHaveClass("land");

    rerender(<NimbleLogo cue={1} />);
    expect(container.querySelector(".logo-word")).toHaveClass("land");
    expect(container.querySelector("svg")).toHaveClass("land");
  });

  it("lands when it appears, if asked", () => {
    const { container } = render(<NimbleLogo enter />);
    expect(container.querySelector(".logo-word")).toHaveClass("land");
  });
});
