import { emit } from "@tauri-apps/api/event";
import { act, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { unavailableTargets, type Platform } from "../runtime/types";
import { mockCommands, type CommandHandlers } from "../test/mockCommands";
import { ACTIVATE_EVENT, ERROR_EVENT } from "./api";
import { DEFAULT_MENU_SETTINGS, type MenuSettings, type MenuStyle } from "./menuSettings";
import Overlay from "./Overlay";
import type { HelpMode, Leader, MenuItem } from "./types";

const slack: MenuItem = {
  type: "action",
  key: "s",
  action: { id: "slack", label: "Slack", targets: { ...unavailableTargets(), macos: { type: "app", app: { kind: "bundleId", id: "com.tinyspeck.slackmacgap" } } } },
};
const tools: MenuItem = {
  type: "submenu",
  key: "m",
  label: "Tools",
  items: [{ type: "workspace", key: "t", label: "Desk", profileId: "desk", mode: "activate" }],
};

function leaderWith(helpMode: HelpMode, changes: Partial<Leader> = {}): Leader {
  return {
    id: "main",
    name: "Main",
    trigger: { key: "MetaRight", mode: "tap", holdMs: 300 },
    helpMode,
    helpDelayMs: 2000,
    items: [slack, tools],
    ...changes,
  };
}

function open(leader: Leader, props: { revision?: string; initialPath?: string[]; platform?: Platform; settings?: MenuSettings } = {}, handlers: CommandHandlers = {}) {
  const calls = mockCommands({ leader_request: () => null, ...handlers });
  render(<Overlay leader={leader} platform={props.platform ?? "macos"} revision={props.revision} initialPath={props.initialPath} settings={props.settings} />);
  const menu = screen.getByRole("dialog", { name: `${leader.name} leader menu` });
  const press = (key: string) => fireEvent.keyDown(menu, { key });
  const allRequests = () => calls.filter(({ cmd }) => cmd === "leader_request").map(({ payload }) => (payload as { request: unknown }).request);
  const isReveal = (request: unknown) => (request as { kind?: string }).kind === "reveal";
  // Revealing the menu is checked on its own; other tests look at what runs.
  const requests = () => allRequests().filter((request) => !isReveal(request));
  const reveals = () => allRequests().filter(isReveal).length;
  return { menu, press, requests, reveals };
}

// Let the event listeners register before emitting to them.
const settle = () => act(async () => {});

describe("Overlay", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => {
    vi.useRealTimers();
  });

  it("names its leader and trigger, takes focus and keeps leader descriptions out of the menu", () => {
    const { menu } = open(leaderWith("delayed", { description: "Daily apps and windows" }));
    expect(menu).toHaveFocus();
    expect(within(screen.getByRole("navigation", { name: "Menu path" })).getByText("Main")).toBeInTheDocument();
    expect(screen.getByText("Tap Right ⌘")).toBeInTheDocument();
    expect(screen.getByText(/Press a key, or/)).toBeInTheDocument();
    expect(screen.queryByText("Daily apps and windows")).not.toBeInTheDocument();
  });

  it("writes how each trigger mode is pressed", () => {
    open(leaderWith("delayed", { trigger: { key: "Tab", mode: "hold", holdMs: 300 } }), { platform: "windows" });
    expect(screen.getByText("Hold Tab")).toBeInTheDocument();
  });

  it("writes a shortcut as is, and nothing for no key", () => {
    open(leaderWith("delayed", { name: "Code", trigger: { key: "Control+Space", mode: "shortcut", holdMs: 300 } }), { platform: "linux" });
    expect(screen.getByText("Ctrl+Space")).toBeInTheDocument();
    open(leaderWith("delayed", { name: "Bare", trigger: { key: "", mode: "tap", holdMs: 300 } }));
    expect(within(screen.getByRole("dialog", { name: "Bare leader menu" })).queryByText(/^Tap/)).not.toBeInTheDocument();
  });

  it("shows hints after the leader's delay, restarted by each key", () => {
    const { press } = open(leaderWith("delayed"));
    expect(screen.queryByRole("list", { name: "Options" })).not.toBeInTheDocument();
    act(() => vi.advanceTimersByTime(1500));
    press("m");
    act(() => vi.advanceTimersByTime(1500));
    expect(screen.queryByRole("list", { name: "Options" })).not.toBeInTheDocument();
    act(() => vi.advanceTimersByTime(500));
    expect(screen.getByRole("list", { name: "Options" })).toHaveTextContent("Desk");
  });

  it("comes into view only once its hints are due, or a key needs an answer", async () => {
    const { press, reveals } = open(leaderWith("delayed"));
    await settle();
    expect(reveals()).toBe(0);
    act(() => vi.advanceTimersByTime(1500));
    press("m");
    act(() => vi.advanceTimersByTime(1500));
    expect(reveals()).toBe(0);
    act(() => vi.advanceTimersByTime(500));
    expect(reveals()).toBe(1);

    const never = open(leaderWith("never", { name: "Quiet" }));
    act(() => vi.advanceTimersByTime(5000));
    expect(never.reveals()).toBe(0);
    never.press("x");
    expect(never.reveals()).toBe(1);
  });

  it("is in view at once when its hints always show", () => {
    const { reveals } = open(leaderWith("always"));
    expect(reveals()).toBe(1);
  });

  it("shows hints at once with ? when delayed", () => {
    const { press } = open(leaderWith("delayed"));
    press("?");
    expect(screen.getByRole("list", { name: "Options" })).toHaveTextContent("Slack");
  });

  it("always shows hints when set to always", () => {
    open(leaderWith("always"));
    const options = screen.getByRole("list", { name: "Options" });
    expect(within(options).getByRole("button", { name: /Slack/ })).toBeInTheDocument();
    expect(within(options).getByRole("button", { name: /Tools/ })).toHaveTextContent("▸");
  });

  it("never shows hints when set to never, even for ?", () => {
    const { press } = open(leaderWith("never"));
    press("?");
    act(() => vi.advanceTimersByTime(5000));
    expect(screen.queryByRole("list", { name: "Options" })).not.toBeInTheDocument();
    expect(screen.getByText(/Press a key, or/)).toBeInTheDocument();
  });

  it("says when a menu is empty", () => {
    open(leaderWith("always", { items: [] }));
    expect(screen.getByText("Nothing in this menu yet.")).toBeInTheDocument();
  });

  it("enters a menu and goes back up", () => {
    const { press } = open(leaderWith("always"));
    press("m");
    const crumbs = screen.getByRole("navigation", { name: "Menu path" });
    expect(crumbs).toHaveTextContent("Main › Tools");
    expect(screen.getByRole("list", { name: "Options" })).toHaveTextContent("Desk");
    press("Backspace");
    expect(crumbs).not.toHaveTextContent("Tools");
  });

  it("opens on the path it was given", () => {
    open(leaderWith("always"), { initialPath: ["m"] });
    expect(screen.getByRole("navigation", { name: "Menu path" })).toHaveTextContent("Main › Tools");
  });

  it("says when nothing is on a key, and keeps its place", () => {
    const { press } = open(leaderWith("always"), { initialPath: ["m"] });
    press("x");
    expect(screen.getByRole("status")).toHaveTextContent("Nothing on x");
    expect(screen.getByRole("navigation", { name: "Menu path" })).toHaveTextContent("Tools");
    press("Backspace");
    expect(screen.queryByRole("status")).not.toBeInTheDocument();
  });

  it("shakes on an unknown key where it can animate", () => {
    const animate = vi.fn();
    Object.defineProperty(HTMLElement.prototype, "animate", { value: animate, configurable: true, writable: true });
    try {
      const { press } = open(leaderWith("delayed"));
      press("x");
      expect(animate).toHaveBeenCalledOnce();
    } finally {
      Reflect.deleteProperty(HTMLElement.prototype, "animate");
    }
  });

  it("ignores a modifier on its own", () => {
    const { press } = open(leaderWith("delayed"));
    press("Shift");
    expect(screen.queryByRole("status")).not.toBeInTheDocument();
  });

  it.each([
    ["linux", "S", false, "s"],
    ["linux", "s", true, "S"],
    ["windows", "S", false, "s"],
    ["windows", "s", true, "S"],
  ] as const)("runs the %s overlay item for %s with Shift %s and Caps Lock on", (platform, key, shiftKey, expected) => {
    const { menu, requests } = open(leaderWith("always", { items: [slack, { ...slack, key: "S" }] }), { platform });
    fireEvent.keyDown(menu, { key, code: "KeyS", shiftKey, modifierCapsLock: true });
    act(() => vi.advanceTimersByTime(150));
    expect(requests()).toEqual([{ kind: "run", leaderId: "main", keys: [expected] }]);
  });

  it("runs items on named keys, telling numpad digits from the top row", async () => {
    const named = (key: string, label: string): MenuItem => ({ ...slack, key, action: { ...slack.action, id: key, label } } as MenuItem);
    const items = [named("F5", "Refresh"), named("Numpad5", "Numpad five"), named("5", "Five"), named("Tab", "Switch"), named("Space", "Spacer"), named("/", "Search")];
    const { menu, requests } = open(leaderWith("always", { items }), { platform: "windows" });
    expect(screen.getByRole("button", { name: /Refresh/ })).toHaveTextContent("F5");
    expect(screen.getByRole("button", { name: /Numpad five/ })).toHaveTextContent("Num 5");
    const fire = async (key: string, code: string) => {
      fireEvent.keyDown(menu, { key, code });
      await act(async () => vi.advanceTimersByTime(140));
    };
    await fire("F5", "F5");
    await fire("5", "Numpad5");
    await fire("5", "Digit5");
    await fire("Tab", "Tab");
    await fire(" ", "Space");
    await fire("/", "Slash");
    expect(requests().map((request) => (request as { keys: string[] }).keys)).toEqual([["F5"], ["Numpad5"], ["5"], ["Tab"], ["Space"], ["/"]]);
    // Shifted / is still the hints key, and an unbound numpad key says which key it was.
    fireEvent.keyDown(menu, { key: "?", code: "Slash" });
    fireEvent.keyDown(menu, { key: "7", code: "Numpad7" });
    expect(screen.getByRole("status")).toHaveTextContent("Nothing on Num 7");
    expect(requests()).toHaveLength(6);
  });

  it("flashes the chosen row, then asks the backend to run it", async () => {
    const { press, requests } = open(leaderWith("always"), { initialPath: ["m"] });
    press("t");
    expect(screen.getByRole("status")).toHaveTextContent("Opening Desk");
    expect(screen.getByRole("button", { name: /Desk/ })).toHaveClass("fire");
    press("Escape");
    expect(requests()).toEqual([]);
    await act(async () => vi.advanceTimersByTime(140));
    expect(requests()).toEqual([{ kind: "run", leaderId: "main", keys: ["m", "t"] }]);
    expect(screen.getByRole("navigation", { name: "Menu path" })).not.toHaveTextContent("Tools");
  });

  it("sends the revision it opened on", async () => {
    const { requests } = open(leaderWith("always"), { revision: "rev-7" });
    fireEvent.click(screen.getByRole("button", { name: /Slack/ }));
    await act(async () => vi.advanceTimersByTime(140));
    expect(requests()).toEqual([{ kind: "run", leaderId: "main", keys: ["s"], revision: "rev-7" }]);
  });

  it("runs at once when the user asked for less motion", async () => {
    vi.stubGlobal("matchMedia", (query: string) => ({ matches: query.includes("reduce"), media: query }));
    try {
      const animate = vi.fn();
      Object.defineProperty(HTMLElement.prototype, "animate", { value: animate, configurable: true, writable: true });
      const { press, requests } = open(leaderWith("delayed"));
      press("x");
      expect(animate).not.toHaveBeenCalled();
      Reflect.deleteProperty(HTMLElement.prototype, "animate");
      press("s");
      await act(async () => {});
      expect(requests()).toEqual([{ kind: "run", leaderId: "main", keys: ["s"] }]);
    } finally {
      vi.unstubAllGlobals();
    }
  });

  it("shows why the backend refused to run", async () => {
    const { press } = open(leaderWith("delayed"), {}, {
      leader_request: () => {
        throw "This action has no target on Linux.";
      },
    });
    press("s");
    await act(async () => vi.advanceTimersByTime(140));
    expect(screen.getByRole("status")).toHaveTextContent("This action has no target on Linux.");
  });

  it("dismisses with Escape, or Backspace at the top", async () => {
    const { press, requests } = open(leaderWith("delayed"), { initialPath: ["m"] });
    press("Escape");
    expect(screen.getByRole("navigation", { name: "Menu path" })).not.toHaveTextContent("Tools");
    press("Backspace");
    await act(async () => {});
    expect(requests()).toEqual([{ kind: "dismiss" }, { kind: "dismiss" }]);
  });

  it("ignores a failed dismiss", async () => {
    const { press } = open(leaderWith("delayed"), {}, {
      leader_request: () => {
        throw "gone";
      },
    });
    press("Escape");
    await act(async () => {});
    expect(screen.queryByRole("status")).not.toBeInTheDocument();
  });

  it("reopens read-only with the reason a run failed", async () => {
    const { press, requests } = open(leaderWith("always"), { initialPath: ["m"] });
    await settle();
    await act(() => emit(ERROR_EVENT, "Slack could not open."));
    expect(screen.getByRole("status")).toHaveTextContent("Slack could not open.");
    expect(screen.queryByRole("list", { name: "Options" })).not.toBeInTheDocument();
    expect(screen.queryByText(/Press a key, or/)).not.toBeInTheDocument();
    press("t");
    press("?");
    await act(async () => vi.advanceTimersByTime(500));
    expect(requests()).toEqual([]);
    expect(screen.getByRole("status")).toHaveTextContent("Slack could not open.");
    press("Backspace");
    await act(async () => {});
    expect(requests()).toEqual([{ kind: "dismiss" }]);
    expect(screen.queryByRole("status")).not.toBeInTheDocument();
    expect(screen.getByRole("list", { name: "Options" })).toHaveTextContent("Slack");
  });

  it("leaves a read-only report with Escape", async () => {
    const { press, requests } = open(leaderWith("delayed"));
    await settle();
    await act(() => emit(ERROR_EVENT, "No."));
    press("Escape");
    await act(async () => {});
    expect(requests()).toEqual([{ kind: "dismiss" }]);
  });

  it("starts over at the path each activation names", async () => {
    const { menu, press } = open(leaderWith("always"));
    await settle();
    press("x");
    menu.blur();
    await act(() => emit(ACTIVATE_EVENT, { path: ["m"] }));
    expect(menu).toHaveFocus();
    expect(screen.getByRole("navigation", { name: "Menu path" })).toHaveTextContent("Tools");
    expect(screen.queryByRole("status")).not.toBeInTheDocument();
    await act(() => emit(ACTIVATE_EVENT, null));
    expect(screen.getByRole("navigation", { name: "Menu path" })).not.toHaveTextContent("Tools");
  });

  describe("glass", () => {
    const glass = (changes: Partial<MenuSettings>): MenuSettings => ({ style: "glassList", place: "center", screen: "pointer", seeThrough: 30, roundness: 16, motion: "lively", ...changes });

    it("is as round and see-through as the settings say", () => {
      const { menu } = open(leaderWith("delayed"), { settings: glass({ roundness: 22, seeThrough: 60 }) });
      expect(menu).toHaveClass("glass");
      expect(menu.style.getPropertyValue("--ov-radius")).toBe("22px");
      expect(menu.style.getPropertyValue("--ov-alpha")).toBe("0.4");
      expect(menu).toHaveAttribute("data-motion", "lively");
    });

    it("stays still and runs at once with motion off", async () => {
      const animate = vi.fn();
      Object.defineProperty(HTMLElement.prototype, "animate", { value: animate, configurable: true, writable: true });
      try {
        const { menu, press, requests } = open(leaderWith("delayed"), { settings: glass({ motion: "off" }) });
        expect(menu).toHaveAttribute("data-motion", "off");
        press("x");
        expect(animate).not.toHaveBeenCalled();
        press("s");
        await act(async () => {});
        expect(requests()).toEqual([{ kind: "run", leaderId: "main", keys: ["s"] }]);
      } finally {
        Reflect.deleteProperty(HTMLElement.prototype, "animate");
      }
    });

    it("moves calmly when the system asks for less motion", () => {
      vi.stubGlobal("matchMedia", (query: string) => ({ matches: query.includes("reduce"), media: query }));
      try {
        const { menu } = open(leaderWith("delayed"), { settings: glass({ motion: "lively" }) });
        expect(menu).toHaveAttribute("data-motion", "calm");
        expect(menu).toHaveClass("m-calm");
      } finally {
        vi.unstubAllGlobals();
      }
    });
  });

  describe("styles", () => {
    const styled = (style: MenuStyle, motion: MenuSettings["motion"] = "lively"): MenuSettings => ({ ...DEFAULT_MENU_SETTINGS, style, motion });
    const fkey: MenuItem = { type: "workspace", key: "F5", label: "Restore", profileId: "desk", mode: "restore" };

    it("opens as a glass list until changed", () => {
      const { menu } = open(leaderWith("always"));
      expect(menu).toHaveAttribute("data-style", "glassList");
      expect(menu).toHaveClass("s-glassList");
      expect(screen.getByText("options")).toBeInTheDocument();
    });

    it("puts Key grid keycaps where they sit on the keyboard and ripples them from the middle", () => {
      const { menu, press, requests } = open(leaderWith("always", { items: [slack, tools, fkey] }), { settings: styled("keyGrid") });
      expect(menu).toHaveClass("s-keyGrid", "m-lively");
      const options = screen.getByRole("list", { name: "Options" });
      const s = within(options).getByRole("button", { name: "s, Slack" }).closest("li") as HTMLElement;
      expect(s.style.left).toBe("98px");
      expect(s.style.top).toBe("112px");
      expect(s.style.getPropertyValue("--i")).toBe("4");
      // A key with no place on the keyboard goes in the area below.
      expect(within(screen.getByRole("list", { name: "More options" })).getByRole("button", { name: "F5, Restore" })).toBeInTheDocument();
      expect(within(options).queryByRole("button", { name: "F5, Restore" })).not.toBeInTheDocument();
      expect(within(options).getByRole("button", { name: "m, Tools" })).toHaveTextContent("▸");
      // The keyboard's other keys show as outlines.
      expect(menu.querySelectorAll(".ov-ghost")).toHaveLength(36);
      fireEvent.click(within(options).getByRole("button", { name: "m, Tools" }));
      expect(screen.getByRole("navigation", { name: "Menu path" })).toHaveTextContent("Tools");
      press("Escape");
      expect(requests()).toContainEqual({ kind: "dismiss" });
    });

    it("keeps many keys with no place on the keyboard reachable in a scrolling area", () => {
      const fkeys: MenuItem[] = Array.from({ length: 24 }, (_, i) => ({ type: "workspace", key: `F${i + 1}`, label: `Desk ${i + 1}`, profileId: "desk", mode: "activate" }));
      const { menu, press } = open(leaderWith("always", { items: [slack, ...fkeys] }), { settings: styled("keyGrid") });
      const more = screen.getByRole("list", { name: "More options" });
      expect(within(more).getAllByRole("button")).toHaveLength(24);
      expect(more.parentElement).toHaveClass("ov-gmore");
      fireEvent.click(within(more).getByRole("button", { name: "F24, Desk 24" }));
      expect(within(more).getByRole("button", { name: "F24, Desk 24" })).toHaveClass("fire");
      // Feedback sits in the header, beside the path.
      press("x");
      expect(within(menu.querySelector(".ov-head") as HTMLElement).getByRole("status")).toHaveTextContent("Opening Desk 24");
    });

    it("says an empty Key grid menu has nothing in it", () => {
      open(leaderWith("always", { items: [] }), { settings: styled("keyGrid") });
      expect(screen.getByText("Nothing in this menu yet.")).toBeInTheDocument();
    });

    it("shrinks Ring keys into two rings for a long menu", () => {
      const letters: MenuItem[] = [..."abcdefghijklmnopqrstuvwxyz"].map((key) => ({ type: "workspace", key, label: `Desk ${key}`, profileId: key, mode: "activate" }));
      open(leaderWith("always", { items: letters }), { settings: styled("ring") });
      const options = screen.getByRole("list", { name: "Options" });
      expect(options).toHaveClass("t-small");
      expect(within(options).getAllByRole("button")).toHaveLength(26);
      expect(within(options).getByRole("button", { name: "z, Desk z" })).toHaveAttribute("title", "Desk z");
    });

    it("waits for a key in Key grid until hints show", () => {
      open(leaderWith("delayed"), { settings: styled("keyGrid") });
      expect(screen.getByText(/Press a key, or/)).toBeInTheDocument();
      expect(screen.queryByRole("list", { name: "Options" })).not.toBeInTheDocument();
    });

    it("lines Dock keycaps up in order, cascading in", async () => {
      const { menu, press, requests } = open(leaderWith("always"), { settings: styled("dock") });
      expect(menu).toHaveClass("s-dock");
      const keys = within(screen.getByRole("list", { name: "Options" })).getAllByRole("button");
      expect(keys.map((key) => key.getAttribute("aria-label"))).toEqual(["s, Slack", "m, Tools"]);
      expect(keys[1].closest("li")?.style.getPropertyValue("--i")).toBe("1");
      expect(keys[1]).toHaveTextContent("Tools ▸");
      expect(menu.querySelector(".ov-desc")).toHaveTextContent("esc");
      press("x");
      expect(within(menu.querySelector(".ov-desc") as HTMLElement).getByRole("status")).toHaveTextContent("Nothing on x");
      fireEvent.click(within(screen.getByRole("list", { name: "Options" })).getByRole("button", { name: "s, Slack" }));
      expect(within(screen.getByRole("list", { name: "Options" })).getByRole("button", { name: "s, Slack" })).toHaveClass("fire");
      await act(async () => vi.advanceTimersByTime(200));
      expect(requests()).toContainEqual({ kind: "run", leaderId: "main", keys: ["s"] });
    });

    it("says an empty Dock menu has nothing in it", () => {
      open(leaderWith("always", { items: [] }), { settings: styled("dock") });
      expect(screen.getByText("Nothing in this menu yet.")).toBeInTheDocument();
    });

    it("sets Ring keys around the hub, flying out from the centre", () => {
      const four: MenuItem[] = ["a", "b", "c", "d"].map((key) => ({ type: "workspace", key, label: key.toUpperCase(), profileId: key, mode: "activate" }));
      const { menu, press } = open(leaderWith("always", { items: [...four, tools] }), { settings: styled("ring") });
      expect(menu).toHaveClass("s-ring");
      const at = (name: string) => within(screen.getByRole("list", { name: "Options" })).getByRole("button", { name }).closest("li") as HTMLElement;
      expect(at("a, A").style.left).toBe("calc(50% + 0px)");
      expect(at("a, A").style.top).toBe("calc(50% - 124px)");
      expect(at("a, A").style.getPropertyValue("--iy")).toBe("124px");
      expect(at("a, A").style.getPropertyValue("--i")).toBe("0");
      expect(screen.getByText("esc to close")).toBeInTheDocument();
      press("m");
      expect(screen.getByRole("navigation", { name: "Menu path" })).toHaveTextContent("Tools");
      expect(screen.getByText("⌫ back")).toBeInTheDocument();
      press("x");
      expect(screen.getByRole("status")).toHaveTextContent("Nothing on x");
      expect(screen.queryByText("⌫ back")).not.toBeInTheDocument();
    });

    it("waits for a key in the Ring's hub, and says when a menu is empty", () => {
      open(leaderWith("delayed"), { settings: styled("ring") });
      expect(screen.getByText(/Press a key, or/)).toBeInTheDocument();
      open(leaderWith("always", { name: "Empty", items: [] }), { settings: styled("ring") });
      expect(screen.getByText("Nothing in this menu yet.")).toBeInTheDocument();
    });

    it.each<MenuStyle>(["keyGrid", "dock", "ring"])("gives a failed run's report the whole %s window", async (style) => {
      const reason = "Couldn't start code: No such file or directory (os error 2)\nTried /usr/local/bin/code and /opt/homebrew/bin/code, and neither could be started.";
      const { menu, press, requests } = open(leaderWith("always"), { settings: styled(style) });
      await settle();
      await act(() => emit(ERROR_EVENT, reason));
      const report = screen.getByRole("status");
      expect(report.textContent).toBe(reason);
      expect(report.parentElement).toHaveClass("ov-report");
      // None of the one-line or clamped feedback spots hold it.
      expect(menu.querySelector(".ov-head, .ov-desc, .ov-hub")).toBeNull();
      expect(screen.queryByRole("list", { name: "Options" })).not.toBeInTheDocument();
      // A key never runs anything from the report; Escape closes it.
      press("s");
      press("Escape");
      await act(async () => {});
      expect(requests()).toEqual([{ kind: "dismiss" }]);
    });

    it("keeps a one-line message in the Key grid's header while the menu is open", () => {
      const { menu, press } = open(leaderWith("always"), { settings: styled("keyGrid") });
      press("x");
      expect(within(menu.querySelector(".ov-head") as HTMLElement).getByRole("status")).toHaveAttribute("title", "Nothing on x");
    });

    it.each<MenuStyle>(["keyGrid", "dock", "ring"])("moves calmly or not at all in %s", (style) => {
      const { menu } = open(leaderWith("always", { name: style }), { settings: styled(style, "calm") });
      expect(menu).toHaveClass("m-calm");
      const other = open(leaderWith("always", { name: `${style} off` }), { settings: styled(style, "off") });
      expect(other.menu).toHaveClass("m-off", `s-${style}`);
    });
  });
});
