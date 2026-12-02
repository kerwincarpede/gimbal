import { fireEvent, render, screen, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { LeadersContext, type Leaders } from "../leader/useLeaders";
import type { Leader, LeaderConfig, LeaderStatus } from "../leader/types";
import type { Platform } from "../runtime/types";
import { HostContext } from "./platform";
import Toolbar, { type View } from "./Toolbar";

function leaderOf(id: string, name: string, key: string, mode: Leader["trigger"]["mode"] = "shortcut"): Leader {
  return { id, name, trigger: { key, mode, holdMs: 300 }, helpMode: "delayed", helpDelayMs: 2000, items: [] };
}

function leadersValue(saved: LeaderConfig | null, status: LeaderStatus | null = null): Leaders {
  return {
    config: saved,
    saved,
    status,
    dirty: false,
    saving: false,
    changedOutside: false,
    error: null,
    recoveredFrom: null,
    edit: () => {},
    save: async () => true,
    discard: () => {},
    reload: () => {},
  };
}

type Badge = Parameters<typeof Toolbar>[0]["updates"];
const NO_VERSION: Badge = { version: null, channel: null, available: null, installing: null, openDialog: () => {} };
const OFFER = { info: { current: "0.9.2", version: "0.9.3", date: null, changes: [] }, fake: false };

function toolbar({ platform = "linux", saved = null, status = null, view = "workspaces", updates = NO_VERSION }: { platform?: Platform; saved?: LeaderConfig | null; status?: LeaderStatus | null; view?: View; updates?: Badge } = {}) {
  const onView = vi.fn();
  const onLeader = vi.fn();
  const onSettings = vi.fn();
  const onUpdates = vi.fn();
  render(
    <HostContext.Provider value={{ platform, wayland: false }}>
      <LeadersContext.Provider value={leadersValue(saved, status)}>
        <Toolbar view={view} onView={onView} onLeader={onLeader} onSettings={onSettings} updates={updates} onUpdates={onUpdates} />
      </LeadersContext.Provider>
    </HostContext.Provider>,
  );
  return { onView, onLeader, onSettings, onUpdates };
}

const STATUS: LeaderStatus = { error: null, suggestions: [], nativeInput: true, portal: { state: "notUsed" } };

describe("Toolbar", () => {
  it("marks the current place and moves between Benches and Leader Cuts", () => {
    const { onView } = toolbar({ view: "workspaces" });
    const nav = screen.getByRole("navigation", { name: "Sections" });
    expect(within(nav).getByRole("button", { name: "Benches" })).toHaveAttribute("aria-current", "page");
    expect(within(nav).getByRole("button", { name: "Leader Cuts" })).not.toHaveAttribute("aria-current");
    fireEvent.click(within(nav).getByRole("button", { name: "Leader Cuts" }));
    expect(onView).toHaveBeenCalledWith("leaders");
  });

  it("moves to Focus and marks it when it is open", () => {
    const { onView } = toolbar({ view: "focus" });
    const nav = screen.getByRole("navigation", { name: "Sections" });
    expect(within(nav).getByRole("button", { name: "Focus" })).toHaveAttribute("aria-current", "page");
    fireEvent.click(within(nav).getByRole("button", { name: "Benches" }));
    expect(onView).toHaveBeenCalledWith("workspaces");
  });

  it("shows no leader keys before any leader is saved", () => {
    toolbar();
    expect(screen.queryByRole("group", { name: "Your leaders" })).not.toBeInTheDocument();
  });

  it("shows each saved leader's key as this platform writes it, and opens that leader", () => {
    const saved = { leaders: [leaderOf("main", "Main", "Control+Alt+Space"), leaderOf("dev", "Dev", "Tab", "hold"), leaderOf("new", "Draft", "")] };
    const { onLeader } = toolbar({ saved, status: STATUS });
    const group = screen.getByRole("group", { name: "Your leaders" });
    const main = within(group).getByRole("button", { name: "Main leader, Ctrl+Alt+Space" });
    expect(main).toHaveTextContent("Ctrl+Alt+Space");
    expect(within(group).getByRole("button", { name: "Dev leader, Hold Tab" })).toHaveTextContent("Tab");
    const draft = within(group).getByRole("button", { name: "Draft leader, No key yet" });
    expect(draft).toHaveTextContent("—");
    expect(draft.querySelector(".live")).toHaveClass("off");
    fireEvent.click(main);
    expect(onLeader).toHaveBeenCalledWith("main");
  });

  it("gives Hyper a decorative mark without changing its accessible name or action", () => {
    const { onLeader } = toolbar({ saved: { leaders: [leaderOf("hyper", "Hyper shortcuts", "Hyper", "hyper")] }, status: STATUS });
    const hyper = screen.getByRole("button", { name: "Hyper shortcuts leader, Hyper" });
    expect(hyper).toHaveTextContent("Hyper");
    expect(hyper.querySelector("svg")).toHaveAttribute("aria-hidden", "true");
    expect(within(hyper).queryByRole("img")).not.toBeInTheDocument();
    fireEvent.click(hyper);
    expect(onLeader).toHaveBeenCalledWith("hyper");
  });

  it("flags leaders that share a key", () => {
    const saved = { leaders: [leaderOf("a", "One", "Control+KeyK"), leaderOf("b", "Two", "Ctrl+K"), leaderOf("c", "Three", "F5")] };
    toolbar({ platform: "macos", saved, status: STATUS });
    expect(screen.getByRole("button", { name: "One leader, ⌃K, needs attention" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Two leader, ⌃K, needs attention" })).toBeInTheDocument();
    const three = screen.getByRole("button", { name: "Three leader, F5" });
    expect(three.querySelector(".live")).not.toHaveClass("warn");
  });

  it("flags every leader when the keys could not be registered", () => {
    toolbar({ saved: { leaders: [leaderOf("a", "One", "F5")] }, status: { ...STATUS, error: "Key is taken" } });
    const one = screen.getByRole("button", { name: "One leader, F5, needs attention" });
    expect(one.querySelector(".live")).toHaveClass("warn");
  });

  it("shows an inactive Caps Lock Tap leader and explains the Hyper setting", () => {
    const saved = { leaders: [leaderOf("caps", "Caps", "CapsLock", "tap")] };
    toolbar({ saved, status: { ...STATUS, hyper: { supported: true, enabled: true, active: true, error: null, quickPress: "escape" } } });
    const button = screen.getByRole("button", { name: "Caps leader, Tap Caps Lock, needs attention" });
    const reason = "To tap Caps Lock for a leader, choose Caps Lock as the Hyper Key and set Quick Press to Does Nothing.";
    expect(button).toHaveAttribute("title", reason);
    expect(button).toHaveAccessibleDescription(reason);
    expect(button.querySelector(".live")).toHaveClass("off");
  });

  it("shows Caps Lock Tap as live when its Hyper shortcut is ready", () => {
    const saved = { leaders: [leaderOf("caps", "Caps", "CapsLock", "tap")] };
    toolbar({ saved, status: { ...STATUS, hyper: { supported: true, enabled: true, active: true, error: null } } });
    const button = screen.getByRole("button", { name: "Caps leader, Tap Caps Lock" });
    expect(button.querySelector(".live")).toHaveClass("live", { exact: true });
  });

  it("opens Settings from the gear, naming the shortcut for this platform", () => {
    const { onSettings } = toolbar({ platform: "macos" });
    const gear = screen.getByRole("button", { name: "Settings" });
    expect(gear).toHaveAttribute("title", "Settings (⌘ ,)");
    fireEvent.click(gear);
    expect(onSettings).toHaveBeenCalledOnce();
  });

  it("names Ctrl , on Linux and Windows", () => {
    toolbar({ platform: "windows" });
    expect(screen.getByRole("button", { name: "Settings" })).toHaveAttribute("title", "Settings (Ctrl ,)");
  });

  describe("the version", () => {
    it("is hidden until the version and channel are known", () => {
      toolbar();
      expect(screen.queryByRole("button", { name: /^Nimble / })).not.toBeInTheDocument();
    });

    it("shows the version and Stable immediately right of Settings in both views, and opens Updates", () => {
      for (const view of ["workspaces", "leaders"] as const) {
        const { onUpdates } = toolbar({ view, updates: { ...NO_VERSION, version: "0.9.2", channel: "stable" } });
        const settings = screen.getAllByRole("button", { name: "Settings" }).pop()!;
        const badge = screen.getAllByRole("button", { name: "Nimble 0.9.2, Stable channel" }).pop()!;
        expect(badge).toHaveTextContent("0.9.2Stable");
        expect(settings.nextElementSibling).toBe(badge);
        expect(badge.closest(".tb-right")).not.toBeNull();
        fireEvent.click(badge);
        expect(onUpdates).toHaveBeenCalledOnce();
      }
    });

    it("shows Edge", () => {
      toolbar({ updates: { ...NO_VERSION, version: "0.9.2", channel: "edge" } });
      expect(screen.getByRole("button", { name: "Nimble 0.9.2, Edge channel" })).toHaveTextContent("Edge");
    });

    it("becomes an Update available chip immediately right of Settings that opens the Updates dialog", () => {
      const openDialog = vi.fn();
      const { onUpdates } = toolbar({ view: "leaders", updates: { ...NO_VERSION, version: "0.9.2", channel: "edge", available: OFFER, openDialog } });
      expect(screen.queryByRole("button", { name: /Edge channel/ })).not.toBeInTheDocument();
      const settings = screen.getByRole("button", { name: "Settings" });
      const chip = screen.getByRole("button", { name: "Update available: Nimble 0.9.3" });
      expect(chip).toHaveTextContent("Update available");
      expect(settings.nextElementSibling).toBe(chip);
      expect(chip.closest(".tb-right")).not.toBeNull();
      fireEvent.click(chip);
      expect(openDialog).toHaveBeenCalledOnce();
      expect(onUpdates).not.toHaveBeenCalled();
    });

    it("shows how far an install has got", () => {
      toolbar({ updates: { ...NO_VERSION, version: "0.9.2", channel: "stable", available: OFFER, installing: { downloaded: 42, total: 100 } } });
      expect(screen.getByRole("button", { name: "Installing Nimble 0.9.3" })).toHaveTextContent("Installing 42%");
    });

    it("says Installing while the size is unknown", () => {
      toolbar({ updates: { ...NO_VERSION, version: "0.9.2", channel: "stable", available: OFFER, installing: { downloaded: 42, total: null } } });
      expect(screen.getByRole("button", { name: "Installing Nimble 0.9.3" })).toHaveTextContent("Installing…");
    });
  });
});
