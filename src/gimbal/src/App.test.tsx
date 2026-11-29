import { render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import App from "./App";
import { mockCommands, type CommandHandlers } from "./test/mockCommands";

function backend(handlers: CommandHandlers = {}) {
  return mockCommands({
    app_info: () => ({ name: "Gimbal", version: "0.1.0" }),
    ...handlers,
  });
}

describe("App", () => {
  it("shows the name, the tagline and that profiles are coming", () => {
    backend();
    render(<App />);
    expect(screen.getByRole("heading", { name: "Gimbal" })).toBeInTheDocument();
    expect(screen.getByText("Cross-platform workspace and profile manager")).toBeInTheDocument();
    expect(screen.getByText("Workspace profiles are coming soon.")).toBeInTheDocument();
  });

  it("shows the name and version from app_info in the footer", async () => {
    const calls = backend({ app_info: () => ({ name: "Gimbal", version: "1.2.3" }) });
    render(<App />);
    const footer = screen.getByRole("contentinfo", { name: "About Gimbal" });
    await waitFor(() => expect(footer).toHaveTextContent("Gimbal 1.2.3"));
    expect(calls.map((call) => call.cmd)).toEqual(["app_info"]);
  });

  it("leaves the footer empty when app_info fails", async () => {
    const calls = backend({
      app_info: () => {
        throw new Error("no backend");
      },
    });
    render(<App />);
    await waitFor(() => expect(calls).toHaveLength(1));
    expect(screen.getByRole("contentinfo", { name: "About Gimbal" })).toBeEmptyDOMElement();
    expect(screen.getByRole("heading", { name: "Gimbal" })).toBeInTheDocument();
  });
});
