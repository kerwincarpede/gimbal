import { act, fireEvent, render, screen } from "@testing-library/react";
import { emit } from "@tauri-apps/api/event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { unavailableTargets } from "../runtime/types";
import { mockCommands } from "../test/mockCommands";
import Overlay from "./Overlay";
import type { LeaderConfig } from "./types";

const config: LeaderConfig = {
  triggers: [{ key: "Control+Alt+Space", mode: "shortcut", path: [], holdMs: 300 }],
  helpMode: "delayed",
  helpDelayMs: 2000,
  items: [
    {
      type: "submenu",
      key: "o",
      label: "Open",
      items: [{ type: "action", key: "b", action: { id: "b", label: "Browser", targets: unavailableTargets() } }],
    },
  ],
};

afterEach(() => vi.useRealTimers());

describe("Overlay", () => {
  it("shows the path at once and the options only after the pause", () => {
    vi.useFakeTimers();
    mockCommands({ leader_request: () => null, "plugin:event|listen": () => 1 });
    render(<Overlay config={config} />);
    const overlay = screen.getByRole("dialog", { name: "Leader menu" });
    fireEvent.keyDown(overlay, { key: "o" });
    expect(screen.getByRole("navigation", { name: "Menu path" })).toHaveTextContent("Leader › Open");
    expect(screen.queryByRole("list", { name: "Options" })).not.toBeInTheDocument();
    act(() => {
      vi.advanceTimersByTime(1500);
    });
    fireEvent.keyDown(overlay, { key: "z" });
    expect(screen.getByRole("status")).toHaveTextContent("Nothing on z");
    act(() => {
      vi.advanceTimersByTime(1500);
    });
    expect(screen.queryByRole("list", { name: "Options" })).not.toBeInTheDocument();
    act(() => {
      vi.advanceTimersByTime(600);
    });
    expect(screen.getByRole("list", { name: "Options" })).toHaveTextContent("Browser");
    expect(screen.getByRole("navigation", { name: "Menu path" })).toHaveTextContent("Leader › Open");
  });

  it("sends only the keys pressed, and the backend runs the action", () => {
    const calls = mockCommands({ leader_request: () => null, "plugin:event|listen": () => 1 });
    render(<Overlay config={config} />);
    const overlay = screen.getByRole("dialog", { name: "Leader menu" });
    fireEvent.keyDown(overlay, { key: "?" });
    expect(screen.getByRole("list", { name: "Options" })).toHaveTextContent("Open");
    fireEvent.keyDown(overlay, { key: "o" });
    fireEvent.keyDown(overlay, { key: "b" });
    expect(calls).toContainEqual(expect.objectContaining({ cmd: "leader_request", payload: { request: { kind: "run", keys: ["o", "b"] } } }));
  });

  it("shows why an action could not run", async () => {
    mockCommands({
      leader_request: () => {
        throw new Error("This command is not trusted yet.");
      },
      "plugin:event|listen": () => 1,
    });
    render(<Overlay config={config} />);
    const overlay = screen.getByRole("dialog", { name: "Leader menu" });
    fireEvent.keyDown(overlay, { key: "o" });
    fireEvent.keyDown(overlay, { key: "b" });
    expect(await screen.findByRole("status")).toHaveTextContent("not trusted yet");
  });

  it("shows a failure the backend reports after closing", async () => {
    mockCommands({ leader_request: () => null });
    render(<Overlay config={config} />);
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 0));
      await emit("leader://error", "The action could not start: no such file");
    });
    expect(screen.getByRole("status")).toHaveTextContent("could not start");
  });

  it("takes keyboard focus when it opens and each time it is activated", async () => {
    mockCommands({ leader_request: () => null });
    render(<Overlay config={config} />);
    const overlay = screen.getByRole("dialog", { name: "Leader menu" });
    expect(overlay).toHaveFocus();
    act(() => overlay.blur());
    expect(overlay).not.toHaveFocus();
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 0));
      await emit("leader://activate");
    });
    expect(overlay).toHaveFocus();
    act(() => overlay.blur());
    await act(async () => {
      await emit("leader://error", "The action could not start: no app is set up to open it");
    });
    expect(overlay).toHaveFocus();
  });

  it("ignores Shift while ? is typed", () => {
    mockCommands({ leader_request: () => null, "plugin:event|listen": () => 1 });
    render(<Overlay config={config} />);
    const overlay = screen.getByRole("dialog", { name: "Leader menu" });
    fireEvent.keyDown(overlay, { key: "Shift" });
    expect(screen.queryByText(/Nothing on Shift/)).not.toBeInTheDocument();
    fireEvent.keyDown(overlay, { key: "?", shiftKey: true });
    expect(screen.getByRole("list", { name: "Options" })).toHaveTextContent("Open");
    expect(screen.queryByText(/Nothing on/)).not.toBeInTheDocument();
  });

  it("goes up with Backspace and dismisses with Escape", () => {
    const calls = mockCommands({ leader_request: () => null, "plugin:event|listen": () => 1 });
    render(<Overlay config={{ ...config, helpMode: "never" }} />);
    const overlay = screen.getByRole("dialog", { name: "Leader menu" });
    fireEvent.keyDown(overlay, { key: "o" });
    fireEvent.keyDown(overlay, { key: "Backspace" });
    expect(screen.getByRole("navigation", { name: "Menu path" })).toHaveTextContent(/^Leader$/);
    fireEvent.keyDown(overlay, { key: "?" });
    expect(screen.queryByRole("list", { name: "Options" })).not.toBeInTheDocument();
    fireEvent.keyDown(overlay, { key: "Escape" });
    expect(calls).toContainEqual(expect.objectContaining({ payload: { request: { kind: "dismiss" } } }));
  });

  it("opens directly at a submenu path and includes the activation revision when running", async () => {
    const calls = mockCommands({ leader_request: () => null });
    render(<Overlay config={config} revision="rev-7" />);
    const overlay = screen.getByRole("dialog", { name: "Leader menu" });
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 0));
      await emit("leader://activate", { config, revision: "rev-7", path: ["o"] });
    });
    expect(screen.getByRole("navigation", { name: "Menu path" })).toHaveTextContent("Leader › Open");
    fireEvent.keyDown(overlay, { key: "b" });
    expect(calls).toContainEqual(
      expect.objectContaining({
        cmd: "leader_request",
        payload: { request: { kind: "run", keys: ["o", "b"], revision: "rev-7" } },
      }),
    );
  });

  it("runs a workspace item by its keys alone and shows a refused or partial activation", async () => {
    const workspaceConfig: LeaderConfig = {
      ...config,
      helpMode: "always",
      items: [{ type: "workspace", key: "w", label: "Work profile", profileId: "work", mode: "activate" }],
    };
    let refuse = true;
    const calls = mockCommands({
      leader_request: () => {
        if (refuse) throw new Error("A workspace profile is already activating.");
        return { id: 2, profileName: "Work", state: "running", items: [] };
      },
    });
    render(<Overlay config={workspaceConfig} />);
    const overlay = screen.getByRole("dialog", { name: "Leader menu" });
    expect(screen.getByRole("list", { name: "Options" })).toHaveTextContent("Work profile");
    fireEvent.keyDown(overlay, { key: "w" });
    expect(await screen.findByRole("status")).toHaveTextContent("already activating");
    refuse = false;
    fireEvent.keyDown(overlay, { key: "w" });
    const runs = calls.filter((call) => call.cmd === "leader_request");
    // The page never names a profile; the backend resolves the stored item.
    expect(runs.map((call) => call.payload)).toEqual([
      { request: { kind: "run", keys: ["w"] } },
      { request: { kind: "run", keys: ["w"] } },
    ]);
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 0));
      await emit("leader://error", "Work was not fully activated. 1 of 2 items failed.");
    });
    expect(screen.getByRole("status")).toHaveTextContent("not fully activated");
  });

  it("never runs or navigates from a reopened report until a trigger opens the menu again", async () => {
    const reportConfig: LeaderConfig = {
      ...config,
      helpMode: "always",
      items: [...config.items, { type: "workspace", key: "w", label: "Work profile", profileId: "work", mode: "activate" }],
    };
    const calls = mockCommands({ leader_request: () => null });
    render(<Overlay config={reportConfig} />);
    const overlay = screen.getByRole("dialog", { name: "Leader menu" });
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 0));
      await emit("leader://error", "Work was not fully activated. It was cancelled.");
    });
    expect(screen.queryByRole("list", { name: "Options" })).not.toBeInTheDocument();
    // Stray typing meant for another app neither runs nor enters a menu.
    for (const key of ["w", "o", "b", "?"]) fireEvent.keyDown(overlay, { key });
    const requests = () => calls.filter((call) => call.cmd === "leader_request").map((call) => call.payload);
    expect(requests()).toEqual([]);
    expect(screen.getByRole("status")).toHaveTextContent("It was cancelled.");
    fireEvent.keyDown(overlay, { key: "Escape" });
    expect(requests()).toEqual([{ request: { kind: "dismiss" } }]);
    await act(async () => {
      await emit("leader://activate");
    });
    fireEvent.keyDown(overlay, { key: "w" });
    expect(requests()).toContainEqual({ request: { kind: "run", keys: ["w"] } });
  });
});
