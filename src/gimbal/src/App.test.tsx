import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import App from "./App";
import { mockCommands, type CommandHandlers } from "./test/mockCommands";

const emptySnapshot = { folder: "/config", revision: "none", document: { version: 1, namespaces: {} }, recoveredFrom: null };

function backend(handlers: CommandHandlers = {}) {
  return mockCommands({
    app_info: () => ({ name: "Gimbal", version: "0.1.0" }),
    fake_update: () => null,
    check_update: () => null,
    runtime_request: ({ request }) => {
      if (request.kind === "platform") return "linux";
      if (request.kind === "load") return emptySnapshot;
      if (request.kind === "startAtLogin") return false;
      if (request.kind === "background") return { tray: true };
      throw new Error(`unexpected ${request.kind}`);
    },
    workspace_request: ({ request }) => {
      if (request.kind === "load") return { folder: "/config", revision: "none", recoveredFrom: null, config: { profiles: [] }, profileErrors: {} };
      if (request.kind === "activation") return null;
      throw new Error(`unexpected ${request.kind}`);
    },
    leader_request: () => ({ shortcut: null, error: null, suggestions: ["Control+Alt+Space"], nativeInput: false, portal: { state: "notUsed" } }),
    ...handlers,
  });
}

/** Lets every pending promise, such as the startup update check, settle and render. */
async function settle() {
  await act(() => new Promise<void>((resolve) => setTimeout(resolve, 0)));
}

describe("App", () => {
  it("shows the name, the tagline and the leader setup", async () => {
    backend();
    render(<App />);
    expect(screen.getByRole("heading", { name: "Gimbal" })).toBeInTheDocument();
    expect(screen.getByText("Cross-platform workspace and profile manager")).toBeInTheDocument();
    expect(await screen.findByRole("region", { name: "Leader menu" })).toBeInTheDocument();
    expect(screen.getByRole("region", { name: "Workspace profiles" })).toBeInTheDocument();
  });

  it("shows the name and version from app_info in the footer", async () => {
    const calls = backend({ app_info: () => ({ name: "Gimbal", version: "1.2.3" }) });
    render(<App />);
    const footer = screen.getByRole("contentinfo", { name: "About Gimbal" });
    await waitFor(() => expect(footer).toHaveTextContent("Gimbal 1.2.3"));
    expect(calls.map((call) => call.cmd)).toContain("app_info");
  });

  it("leaves the footer empty when app_info fails", async () => {
    const calls = backend({
      app_info: () => {
        throw new Error("no backend");
      },
    });
    render(<App />);
    await waitFor(() => expect(calls.map((call) => call.cmd)).toContain("app_info"));
    expect(screen.getByRole("contentinfo", { name: "About Gimbal" })).toBeEmptyDOMElement();
    expect(screen.getByRole("heading", { name: "Gimbal" })).toBeInTheDocument();
  });

  it("checks for an update at startup and offers nothing when up to date", async () => {
    const calls = backend();
    render(<App />);
    await waitFor(() => expect(calls.map((call) => call.cmd)).toContain("check_update"));
    await settle();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("offers the Stable update it finds, and Not now puts the prompt away", async () => {
    const calls = backend({ check_update: () => "0.2.0" });
    render(<App />);
    expect(await screen.findByRole("dialog", { name: "Gimbal 0.2.0 is ready. Install and restart?" })).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Not now" }));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(calls.map((call) => call.cmd)).not.toContain("install_update");
  });

  it("stays silent when the update check fails", async () => {
    const calls = backend({
      check_update: () => {
        throw "Could not check for updates: 404 Not Found";
      },
    });
    render(<App />);
    await waitFor(() => expect(calls.map((call) => call.cmd)).toContain("check_update"));
    await settle();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("offers the fake update GIMBAL_FAKE_UPDATE sets, without checking GitHub", async () => {
    const calls = backend({ fake_update: () => "99.0.0" });
    render(<App />);
    expect(await screen.findByRole("dialog", { name: "Gimbal 99.0.0 is ready. Install and restart?" })).toBeInTheDocument();
    expect(calls.map((call) => call.cmd)).not.toContain("check_update");
    fireEvent.click(screen.getByRole("button", { name: "Install and restart" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(calls.map((call) => call.cmd)).not.toContain("install_update");
  });
});
