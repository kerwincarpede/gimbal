import { render } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import FileText from "./FileText";

describe("FileText", () => {
  it("shows file names as code and leaves the rest as text", () => {
    const { container } = render(<p><FileText text="leaders.toml has a mistake; Nimble opened leaders.last-good.toml." /></p>);
    expect([...container.querySelectorAll("code")].map((c) => c.textContent)).toEqual(["leaders.toml", "leaders.last-good.toml"]);
    expect(container.textContent).toBe("leaders.toml has a mistake; Nimble opened leaders.last-good.toml.");
  });

  it("leaves text without file names alone", () => {
    const { container } = render(<p><FileText text="Each desk needs a name." /></p>);
    expect(container.querySelector("code")).toBeNull();
  });
});
