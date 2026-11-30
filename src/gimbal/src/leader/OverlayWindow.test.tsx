import { emit } from "@tauri-apps/api/event";
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import type { Platform } from "../runtime/types";
import { mockCommands, type CommandHandlers } from "../test/mockCommands";
import { ACTIVATE_EVENT, MENU_SETTINGS_EVENT } from "./api";
import type { MenuSettings } from "./menuSettings";
import OverlayWindow from "./OverlayWindow";
import type { Leader, LoadedConfig } from "./types";

function leader(id: string, name: string, changes: Partial<Leader> = {}): Leader {
  return {
    id,
    name,
    trigger: { key: "MetaRight", mode: "tap", holdMs: 300 },
    helpMode: "always",
    helpDelayMs: 2000,
    items: [{ type: "submenu", key: "m", label: "Tools", items: [{ type: "workspace", key: "t", label: "Desk", profileId: "desk", mode: "activate" }] }],
    ...changes,
  };
}

const loaded = (leaders: Leader[], revision = "rev-1"): LoadedConfig => ({ config: { leaders }, revision, recoveredFrom: null });

function start(load: () => LoadedConfig, platform: () => Platform = () => "macos", handlers: CommandHandlers = {}) {
  const calls = mockCommands({
    runtime_request: ({ request }) => {
      if (request.kind !== "platform") throw new Error(`Unexpected ${request.kind}`);
      return platform();
    },
    leader_request: ({ request }) => {
      if (request.kind === "load") return load();
      return null;
    },
    ...handlers,
  });
  render(<OverlayWindow />);
  // Reading the menu settings happens once on every start, and revealing the
  // menu is the overlay's own concern; the tests below follow the menu.
  const allRequests = () => calls.filter(({ cmd }) => cmd === "leader_request").map(({ payload }) => (payload as { request: { kind: string } }).request);
  const leaderRequests = () => allRequests().filter((request) => request.kind !== "menuSettings" && request.kind !== "reveal");
  return { leaderRequests, allRequests };
}

describe("OverlayWindow", () => {
  it("opens on the first saved leader, on this platform", async () => {
    const { leaderRequests } = start(() => loaded([leader("main", "Main"), leader("code", "Code")]), () => "windows");
    expect(await screen.findByRole("dialog", { name: "Main leader menu" })).toBeInTheDocument();
    expect(await screen.findByText("Tap Right Win")).toBeInTheDocument();
    expect(leaderRequests()).toEqual([{ kind: "load" }]);
  });

  it("keeps its placeholder when nothing is saved or the backend fails", async () => {
    start(() => loaded([]), () => {
      throw new Error("no platform");
    });
    await waitFor(() => expect(screen.getByRole("dialog", { name: "Leader leader menu" })).toBeInTheDocument());
    await act(async () => {});
    expect(screen.getByRole("dialog", { name: "Leader leader menu" })).toBeInTheDocument();
  });

  it("ignores a failed load", async () => {
    start(() => {
      throw new Error("unreadable");
    });
    await act(async () => {});
    expect(screen.getByRole("dialog", { name: "Leader leader menu" })).toBeInTheDocument();
  });

  it("follows the leader and path each activation names, and runs with its revision", async () => {
    const { leaderRequests } = start(() => loaded([leader("main", "Main")]));
    await screen.findByRole("dialog", { name: "Main leader menu" });
    await act(() => emit(ACTIVATE_EVENT, { leader: leader("code", "Code"), revision: "rev-9", path: ["m"] }));
    expect(screen.getByRole("dialog", { name: "Code leader menu" })).toHaveFocus();
    expect(screen.getByRole("navigation", { name: "Menu path" })).toHaveTextContent("Code › Tools");

    // Focus after an activation keeps the leader it named.
    await act(async () => {
      window.dispatchEvent(new Event("focus"));
    });
    expect(screen.getByRole("dialog", { name: "Code leader menu" })).toBeInTheDocument();
    expect(leaderRequests()).toEqual([{ kind: "load" }]);

    fireEvent.click(screen.getByRole("button", { name: /Desk/ }));
    await waitFor(() => expect(leaderRequests()).toContainEqual({ kind: "run", leaderId: "code", keys: ["m", "t"], revision: "rev-9" }));
  });

  it("opens an activation at the root when it names no path", async () => {
    start(() => loaded([leader("main", "Main")]));
    await screen.findByRole("dialog", { name: "Main leader menu" });
    const partial = { leader: leader("code", "Code"), revision: "rev-2" };
    await act(() => emit(ACTIVATE_EVENT, partial));
    expect(screen.getByRole("navigation", { name: "Menu path" })).toHaveTextContent(/^Code$/);
  });

  it("reloads the first leader on an activation without one, and on focus", async () => {
    let revision = 1;
    const { leaderRequests } = start(() => loaded([leader("main", `Main ${revision}`)], `rev-${revision}`));
    await screen.findByRole("dialog", { name: "Main 1 leader menu" });
    revision = 2;
    await act(() => emit(ACTIVATE_EVENT, null));
    expect(await screen.findByRole("dialog", { name: "Main 2 leader menu" })).toBeInTheDocument();
    revision = 3;
    await act(async () => {
      window.dispatchEvent(new Event("focus"));
    });
    expect(await screen.findByRole("dialog", { name: "Main 3 leader menu" })).toBeInTheDocument();
    expect(leaderRequests()).toEqual([{ kind: "load" }, { kind: "load" }, { kind: "load" }]);
  });

  it("drops a load that a newer activation overtook", async () => {
    let finish: (value: LoadedConfig) => void = () => {};
    start(() => loaded([leader("main", "Main")]), undefined, {
      leader_request: ({ request }) => {
        if (request.kind !== "load") return null;
        return new Promise<LoadedConfig>((resolve) => (finish = resolve));
      },
    });
    await act(async () => {});
    await act(() => emit(ACTIVATE_EVENT, { leader: leader("code", "Code"), revision: "rev-9", path: [] }));
    await act(async () => finish(loaded([leader("main", "Main")])));
    expect(screen.getByRole("dialog", { name: "Code leader menu" })).toBeInTheDocument();
  });

  it("dresses the menu in this computer's settings and follows changes", async () => {
    const saved: MenuSettings = { style: "dock", place: "topRight", screen: "main", seeThrough: 50, roundness: 8, motion: "off" };
    const { allRequests } = start(() => loaded([leader("main", "Main")]), () => "macos", {
      leader_request: ({ request }) => (request.kind === "load" ? loaded([leader("main", "Main")]) : request.kind === "menuSettings" ? saved : null),
    });
    const menu = await screen.findByRole("dialog", { name: "Main leader menu" });
    expect(document.documentElement).toHaveClass("overlay-window");
    await waitFor(() => expect(menu.style.getPropertyValue("--ov-radius")).toBe("8px"));
    expect(menu.style.getPropertyValue("--ov-alpha")).toBe("0.5");
    expect(menu).toHaveAttribute("data-motion", "off");
    expect(menu).toHaveAttribute("data-style", "dock");
    expect(allRequests()).toContainEqual({ kind: "menuSettings" });
    await act(() => emit(MENU_SETTINGS_EVENT, { ...saved, style: "ring", roundness: 24, motion: "calm" }));
    await waitFor(() => expect(screen.getByRole("dialog", { name: "Main leader menu" }).style.getPropertyValue("--ov-radius")).toBe("24px"));
    expect(screen.getByRole("dialog", { name: "Main leader menu" })).toHaveAttribute("data-motion", "calm");
    expect(screen.getByRole("dialog", { name: "Main leader menu" })).toHaveAttribute("data-style", "ring");
  });

  it("keeps the default look when the settings cannot be read", async () => {
    start(() => loaded([leader("main", "Main")]), () => "macos", {
      leader_request: ({ request }) => {
        if (request.kind === "menuSettings") throw new Error("no");
        return request.kind === "load" ? loaded([leader("main", "Main")]) : null;
      },
    });
    const menu = await screen.findByRole("dialog", { name: "Main leader menu" });
    expect(menu.style.getPropertyValue("--ov-radius")).toBe("16px");
    expect(menu).toHaveAttribute("data-motion", "lively");
    expect(menu).toHaveAttribute("data-style", "glassList");
  });
});
