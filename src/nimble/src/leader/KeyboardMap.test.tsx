import { fireEvent, render, screen, within } from "@testing-library/react";
import { resetSettings, setting } from "../runtime/settingStore";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { HostContext } from "../app/platform";
import { unavailableTargets } from "../runtime/types";
import KeyboardMap from "./KeyboardMap";
import type { Leader, MenuItem } from "./types";

const slack: MenuItem = {
  type: "action",
  key: "a",
  action: { id: "slack", label: "Slack", targets: { ...unavailableTargets(), macos: { type: "app", app: { kind: "bundleId", id: "com.tinyspeck.slackmacgap" } } } },
};
const notes: MenuItem = {
  type: "action",
  key: "f",
  action: { id: "notes", label: "Notes", targets: { ...unavailableTargets(), macos: { type: "folder", path: "~/Notes" } } },
};
const tools: MenuItem = {
  type: "submenu",
  key: "m",
  label: "Tools",
  items: [{ type: "action", key: "t", action: { id: "term", label: "Terminal", targets: { ...unavailableTargets(), macos: { type: "url", url: "https://example.com" } } } }],
};
const comma: MenuItem = { type: "workspace", key: ",", label: "Desk", profileId: "desk", mode: "activate" };
const twin: MenuItem = { type: "workspace", key: "a", label: "Twin", profileId: "desk", mode: "restore" };
const bang: MenuItem = { type: "workspace", key: "!", label: "Shout", profileId: "desk", mode: "activate" };
const named = (key: string, label: string): MenuItem => ({ type: "workspace", key, label, profileId: "desk", mode: "activate" });

const main: Leader = {
  id: "main",
  name: "Main",
  trigger: { key: "MetaRight", mode: "tap", holdMs: 300 },
  helpMode: "delayed",
  helpDelayMs: 2000,
  items: [slack, notes, tools, comma, bang],
};
const other: Leader = { ...main, id: "other", name: "Code", trigger: { key: "", mode: "shortcut", holdMs: 300 }, items: [] };

function show(props: Partial<Parameters<typeof KeyboardMap>[0]> = {}) {
  const handlers = {
    onPath: vi.fn(),
    onSelect: vi.fn(),
    onOpen: vi.fn(),
    onFree: vi.fn(),
    onAdd: vi.fn(),
    onLeader: vi.fn(),
  };
  const view = render(
    <KeyboardMap leader={main} leaders={[main, other]} path={[]} selectedKey={null} adding={null} direction={0} {...handlers} {...props} />,
  );
  return { ...handlers, ...view };
}

describe("KeyboardMap", () => {
  it("names each key's kind and label, and marks the free ones", () => {
    show({ selectedKey: "a" });
    const keys = screen.getByRole("group", { name: "Keys in this menu" });
    expect(within(keys).getByRole("button", { name: "A, App, Slack" })).toHaveAttribute("aria-pressed", "true");
    expect(within(keys).getByRole("button", { name: "F, Folder, Notes" })).not.toHaveAttribute("aria-pressed");
    expect(within(keys).getByRole("button", { name: "M, Menu, Tools" })).toHaveTextContent("▸");
    expect(within(keys).getByRole("button", { name: "B, free" })).toBeInTheDocument();
    expect(within(keys).getByRole("button", { name: ",, Launch, Desk" })).toBeInTheDocument();
    // A shifted key has no place of its own on the map, so it is listed apart.
    expect(screen.getByText("Other keys")).toBeInTheDocument();
    expect(within(keys).getByRole("button", { name: "!, Launch, Shout" })).toBeInTheDocument();
    expect(within(screen.getByRole("group", { name: "Show only" })).getByRole("button", { name: "Rearrange" })).toHaveAttribute("aria-pressed", "false");
    expect(screen.queryByText(/or a breadcrumb goes up/)).not.toBeInTheDocument();
  });

  it("fades the keys of other kinds while a kind's tag is on", () => {
    show();
    const tags = screen.getByRole("group", { name: "Show only" });
    const app = screen.getByRole("button", { name: "A, App, Slack" });
    const folder = screen.getByRole("button", { name: "F, Folder, Notes" });
    fireEvent.click(within(tags).getByRole("button", { name: "App" }));
    expect(within(tags).getByRole("button", { name: "App" })).toHaveAttribute("aria-pressed", "true");
    expect(app).not.toHaveClass("dim");
    expect(folder).toHaveClass("dim");
    expect(screen.getByRole("button", { name: "B, free" })).toHaveClass("dim");
    fireEvent.click(within(tags).getByRole("button", { name: "Folder" }));
    expect(app).toHaveClass("dim");
    expect(folder).not.toHaveClass("dim");
    fireEvent.click(within(tags).getByRole("button", { name: "Folder" }));
    expect(within(tags).getByRole("button", { name: "Folder" })).toHaveAttribute("aria-pressed", "false");
    expect(app).not.toHaveClass("dim");
    expect(folder).not.toHaveClass("dim");
  });

  it("selects a set key, opens a menu on double-click and picks a free key", () => {
    const { onSelect, onOpen, onFree } = show();
    fireEvent.click(screen.getByRole("button", { name: "A, App, Slack" }));
    expect(onSelect).toHaveBeenCalledWith("a");
    fireEvent.doubleClick(screen.getByRole("button", { name: "A, App, Slack" }));
    expect(onOpen).not.toHaveBeenCalled();
    fireEvent.doubleClick(screen.getByRole("button", { name: "M, Menu, Tools" }));
    expect(onOpen).toHaveBeenCalledWith("m");
    fireEvent.click(screen.getByRole("button", { name: "Q, free" }));
    expect(onFree).toHaveBeenCalledWith("q");
    fireEvent.doubleClick(screen.getByRole("button", { name: "Q, free" }));
    expect(onOpen).toHaveBeenCalledOnce();
  });

  it("marks a key two items share", () => {
    show({ leader: { ...main, items: [slack, twin] } });
    expect(screen.getByRole("button", { name: "A, App, Slack" })).toHaveClass("dup");
  });

  it("asks what a free key should do, and adds that kind", () => {
    const { onAdd, onFree } = show({ adding: "b", direction: 1 });
    expect(screen.getByRole("button", { name: "B, free" })).toHaveAttribute("aria-pressed", "true");
    const menu = screen.getByRole("menu", { name: "Add on b" });
    expect(menu).toHaveTextContent("What should b do?");
    expect(within(menu).getByRole("menuitem", { name: "Open app" })).toHaveFocus();
    fireEvent.click(within(menu).getByRole("menuitem", { name: "Open folder" }));
    expect(onAdd).toHaveBeenCalledWith("b", "folder");
    fireEvent.click(within(menu).getByRole("menuitem", { name: "Cancel" }));
    expect(onFree).toHaveBeenLastCalledWith(null);
    fireEvent.click(screen.getByRole("button", { name: "B, free" }));
    expect(onFree).toHaveBeenCalledTimes(2);
    expect(onFree).toHaveBeenLastCalledWith(null);
  });

  it("closes the add menu with Escape", () => {
    const { onFree } = show({ adding: "b" });
    const menu = screen.getByRole("menu", { name: "Add on b" });
    fireEvent.keyDown(menu, { key: "Enter" });
    expect(onFree).not.toHaveBeenCalled();
    fireEvent.keyDown(menu, { key: "Escape" });
    expect(onFree).toHaveBeenCalledWith(null);
  });

  it("shows the path in breadcrumbs and goes up from one", () => {
    const { onPath } = show({ path: ["m"], direction: -1 });
    const crumbs = screen.getByRole("navigation", { name: "Menu path" });
    expect(within(crumbs).getByRole("button", { name: "Tools" })).toHaveAttribute("aria-current", "location");
    expect(within(crumbs).getByRole("button", { name: "Main" })).not.toHaveAttribute("aria-current");
    expect(screen.getByRole("button", { name: "T, Website, Terminal" })).toBeInTheDocument();
    expect(screen.getByText(/or a breadcrumb goes up/)).toBeInTheDocument();
    fireEvent.click(within(crumbs).getByRole("button", { name: "Main" }));
    expect(onPath).toHaveBeenCalledWith([]);
  });

  it("draws an empty map for a path that no longer exists", () => {
    show({ path: ["gone"] });
    expect(screen.getByRole("button", { name: "A, free" })).toBeInTheDocument();
    expect(screen.queryByText("Other keys")).not.toBeInTheDocument();
  });

  it("lists every leader's key and switches leaders", () => {
    const { onLeader } = show();
    expect(screen.getByRole("button", { name: "Main leader, Tap Right ⌘, this leader" })).toHaveTextContent("This leader");
    const code = screen.getByRole("button", { name: "Code leader, No key yet" });
    expect(code).toHaveTextContent("—");
    fireEvent.click(code);
    expect(onLeader).toHaveBeenCalledWith("other");
  });

  it("writes keys as this platform does", () => {
    render(
      <HostContext.Provider value={{ platform: "windows", wayland: false }}>
        <KeyboardMap leader={main} leaders={[main]} path={[]} selectedKey={null} adding={null} direction={0} onPath={vi.fn()} onSelect={vi.fn()} onOpen={vi.fn()} onFree={vi.fn()} onAdd={vi.fn()} onLeader={vi.fn()} />
      </HostContext.Provider>,
    );
    expect(screen.getByRole("button", { name: "Main leader, Tap Right Win, this leader" })).toBeInTheDocument();
    // Slack is only set up on macOS, so it still counts as an app here.
    expect(screen.getByRole("button", { name: "A, App, Slack" })).toBeInTheDocument();
  });

  it("lays out a full-size keyboard with the function row, navigation keys and numpad", () => {
    show({ leader: { ...main, items: [named("F5", "Refresh"), named("Numpad5", "Numpad five"), named("5", "Five")] } });
    const keys = screen.getByRole("group", { name: "Keys in this menu" });
    const f5 = within(keys).getByRole("button", { name: "F5, Launch, Refresh" });
    const at = (element: HTMLElement) => [element.style.getPropertyValue("--x"), element.style.getPropertyValue("--y")];
    expect(at(f5)).toEqual(["6.5", "0"]);
    expect(at(within(keys).getByRole("button", { name: "Numpad 5, Launch, Numpad five" }))).toEqual(["19.5", "3.5"]);
    expect(at(within(keys).getByRole("button", { name: "5, Launch, Five" }))).toEqual(["5", "1.5"]);
    expect(at(within(keys).getByRole("button", { name: "Tab, free" }))).toEqual(["0", "2.5"]);
    expect(at(within(keys).getByRole("button", { name: "Up Arrow, free" }))).toEqual(["16.25", "4.5"]);
    for (const name of ["F12, free", "Space, free", "Enter, free", "Page Up, free", "Forward Delete, free", "Numpad Enter, free", "Numpad +, free", "/, free", "F13, free"]) {
      expect(within(keys).getByRole("button", { name })).toBeEnabled();
    }
    expect(within(keys).getByRole("button", { name: "Page Up, free" })).toHaveTextContent("⇞");
    // A long legend on a narrow key, such as the Mac numpad's clear, is set smaller to stay inside it.
    expect(within(keys).getByRole("button", { name: /^Clear,/ })).toHaveClass("tight");
    expect(within(keys).getByRole("button", { name: "Enter, free" })).not.toHaveClass("tight");
    expect(within(keys).getByRole("button", { name: "F12, free" })).not.toHaveClass("tight");
    expect(within(keys).queryByRole("button", { name: /^\?,/ })).not.toBeInTheDocument();
    expect(screen.queryByText("Other keys")).not.toBeInTheDocument();
  });

  it("fits the numpad's Enter legend inside its keycap on Windows and Linux", () => {
    render(
      <HostContext.Provider value={{ platform: "windows", wayland: false }}>
        <KeyboardMap leader={main} leaders={[main]} path={[]} selectedKey={null} adding="NumpadEnter" direction={0} onPath={vi.fn()} onSelect={vi.fn()} onOpen={vi.fn()} onFree={vi.fn()} onAdd={vi.fn()} onLeader={vi.fn()} />
      </HostContext.Provider>,
    );
    const keys = screen.getByRole("group", { name: "Keys in this menu" });
    expect(within(keys).getByRole("button", { name: "Numpad Enter, free" })).toHaveClass("tight");
    expect(screen.getByText("What should", { exact: false })).toHaveTextContent("What should Num Enter do?");
  });

  it("marks reserved and unavailable keys apart from free ones", () => {
    show();
    const keys = screen.getByRole("group", { name: "Keys in this menu" });
    expect(within(keys).getByRole("button", { name: "Escape, kept in every menu: Close" })).toBeDisabled();
    expect(within(keys).getByRole("button", { name: "Backspace, kept in every menu: Back" })).toHaveClass("rsv");
    const caps = within(keys).getByRole("button", { name: "Caps Lock, not used in menus" });
    expect(caps).toBeDisabled();
    expect(caps).toHaveClass("na");
    expect(within(keys).getByRole("button", { name: "Fn, not used in menus" })).toHaveTextContent("fn");
    expect(within(keys).getByRole("button", { name: "G, free" })).toHaveClass("free");
    expect(screen.getByText(/Striped keys are kept for every menu/)).toBeInTheDocument();
  });

  it("writes each platform's legends", () => {
    render(
      <HostContext.Provider value={{ platform: "windows", wayland: false }}>
        <KeyboardMap leader={{ ...main, items: [] }} leaders={[main]} path={[]} selectedKey={null} adding={null} direction={0} onPath={vi.fn()} onSelect={vi.fn()} onOpen={vi.fn()} onFree={vi.fn()} onAdd={vi.fn()} onLeader={vi.fn()} />
      </HostContext.Provider>,
    );
    const keys = screen.getByRole("group", { name: "Keys in this menu" });
    expect(within(keys).getByRole("button", { name: "Insert, free" })).toHaveTextContent("Ins");
    expect(within(keys).getByRole("button", { name: "Delete, free" })).toHaveTextContent("Del");
    expect(within(keys).getByRole("button", { name: "Print Screen, not used in menus" })).toHaveTextContent("PrtSc");
    expect(within(keys).queryByRole("button", { name: /^F13/ })).not.toBeInTheDocument();
    expect(within(keys).getByRole("button", { name: /^Right Windows, not used in menus/ })).toHaveTextContent("Win");
  });

  it("marks leader keys in place without hiding the item on them", () => {
    const tab: Leader = { ...main, trigger: { key: "Tab", mode: "tap", holdMs: 300 }, items: [named("Tab", "Switch")] };
    const chord: Leader = { ...other, trigger: { key: "Control+Alt+KeyK", mode: "shortcut", holdMs: 300 } };
    const { onLeader, onSelect } = show({ leader: tab, leaders: [tab, chord] });
    const keys = screen.getByRole("group", { name: "Keys in this menu" });
    const own = within(keys).getByRole("button", { name: "Tab, Launch, Switch, this leader's key: Tap Tab" });
    expect(own).toHaveClass("leadk");
    expect(own).toHaveTextContent("Switch");
    expect(own).toHaveTextContent("Leader");
    fireEvent.click(own);
    expect(onSelect).toHaveBeenCalledWith("Tab");
    const k = within(keys).getByRole("button", { name: "K, free, Code leader's key: ⌃⌥K" });
    expect(k).toHaveClass("oleadk");
    expect(k).toHaveTextContent("⌃⌥ Code");
    fireEvent.click(screen.getByRole("button", { name: "Code leader, ⌃⌥K" }));
    expect(onLeader).toHaveBeenCalledWith("other");
  });

  it("marks a leader on a key menus can't use", () => {
    show();
    const meta = within(screen.getByRole("group", { name: "Keys in this menu" })).getByRole("button", { name: "Right Command, not used in menus, this leader's key: Tap Right ⌘" });
    expect(meta).toHaveClass("trig", "leadk");
  });

  it("closes the add menu on a click elsewhere, and moves it to another free key", () => {
    const { onFree, onSelect } = show({ adding: "b" });
    const menu = screen.getByRole("menu", { name: "Add on b" });
    fireEvent.pointerDown(within(menu).getByRole("menuitem", { name: "Open app" }));
    expect(onFree).not.toHaveBeenCalled();
    const q = screen.getByRole("button", { name: "Q, free" });
    fireEvent.pointerDown(q);
    expect(onFree).not.toHaveBeenCalled();
    fireEvent.click(q);
    expect(onFree).toHaveBeenLastCalledWith("q");
    fireEvent.pointerDown(screen.getByRole("button", { name: "A, App, Slack" }));
    expect(onFree).toHaveBeenLastCalledWith(null);
    fireEvent.click(screen.getByRole("button", { name: "A, App, Slack" }));
    expect(onSelect).toHaveBeenCalledWith("a");
    onFree.mockClear();
    fireEvent.pointerDown(document.body);
    expect(onFree).toHaveBeenCalledWith(null);
  });

  it("closes the add menu on Escape anywhere and returns to its key", () => {
    const { onFree } = show({ adding: "F5" });
    expect(screen.getByRole("menu", { name: "Add on F5" })).toHaveTextContent("What should F5 do?");
    fireEvent.keyDown(document.body, { key: "Escape" });
    expect(onFree).toHaveBeenCalledWith(null);
    expect(screen.getByRole("button", { name: "F5, free" })).toHaveFocus();
  });

  it("stops listening once the add menu closes", () => {
    const { onFree, rerender } = show({ adding: "b" });
    rerender(<KeyboardMap leader={main} leaders={[main, other]} path={[]} selectedKey={null} adding={null} direction={0} onPath={vi.fn()} onSelect={vi.fn()} onOpen={vi.fn()} onFree={onFree} onAdd={vi.fn()} onLeader={vi.fn()} />);
    fireEvent.pointerDown(document.body);
    fireEvent.keyDown(document.body, { key: "Escape" });
    expect(onFree).not.toHaveBeenCalled();
  });

  it("fades Caps Lock unless it opens a leader, and marks it as Hyper when Hyper is on", () => {
    const capsKey = () => document.querySelector<HTMLElement>('.kk[aria-label^="Caps Lock"]')!;
    const { rerender, ...handlers } = show();
    expect(capsKey()).toHaveClass("na");
    expect(within(capsKey()).queryByText("Hyper")).not.toBeInTheDocument();

    const caps: Leader = { ...main, trigger: { key: "CapsLock", mode: "tap", holdMs: 300 } };
    const props = { leaders: [caps, other], path: [], selectedKey: null, adding: null, direction: 0, ...handlers };
    rerender(<KeyboardMap leader={caps} {...props} />);
    expect(capsKey()).toHaveClass("trig", "leadk");
    expect(capsKey()).not.toHaveClass("na");
    expect(within(capsKey()).getByText("⇪ Caps Lock")).toBeInTheDocument();
    expect(within(capsKey()).getByText("Leader")).toBeInTheDocument();
    expect(within(capsKey()).queryByText("Hyper")).not.toBeInTheDocument();

    rerender(<KeyboardMap leader={caps} {...props} hyper />);
    expect(within(capsKey()).getByText("Hyper")).toBeInTheDocument();
    expect(capsKey()).toHaveClass("hyper-trigger");
    const hyperLabel = within(capsKey()).getByText("Hyper").closest(".hyper-label");
    expect(hyperLabel).toHaveClass("kk-n");
    expect(hyperLabel?.querySelector("svg")).toHaveAttribute("aria-hidden", "true");
    expect(capsKey().querySelector(".kk-l")?.nextElementSibling).toBe(hyperLabel);
    expect(within(capsKey()).getByText("Hyper").closest(".kk-lds")).toBeNull();
    expect(within(capsKey()).getByText("Leader")).toBeInTheDocument();
    expect(capsKey()).toHaveAccessibleName(/Hyper/);
    // Other modifiers stay faded.
    expect(document.querySelector('.kk[aria-label^="Left Shift"], .kk[aria-label^="Shift"]')).toHaveClass("na");

    // When another key is chosen as Hyper, that key gets the Hyper badge instead.
    rerender(<KeyboardMap leader={main} {...props} hyper="rightOption" hyperIncludeShift={false} />);
    const rightOpt = document.querySelector<HTMLElement>('.kk[aria-label^="Right Option"]')!;
    expect(within(rightOpt).getByText("Hyper")).toBeInTheDocument();
    expect(rightOpt).toHaveAccessibleName(/⌃⌥⌘/);
    expect(within(rightOpt).getByText("Hyper").closest(".hyper-label")).toHaveClass("kk-n");
    expect(within(capsKey()).queryByText("Hyper")).not.toBeInTheDocument();
    expect(capsKey()).not.toHaveClass("hyper-trigger");
  });

  it("outlines the Hyper key like a leader's own key while the Hyper leader is shown", () => {
    const capsKey = () => document.querySelector<HTMLElement>('.kk[aria-label^="Caps Lock"]')!;
    const hyperLeader: Leader = { ...other, trigger: { key: "Hyper", mode: "hyper", holdMs: 300 } };
    const { rerender, ...handlers } = show();
    const props = { leaders: [main, hyperLeader], path: [], selectedKey: null, adding: null, direction: 0, ...handlers };
    rerender(<KeyboardMap leader={main} {...props} hyper />);
    expect(capsKey()).toHaveClass("hyper-trigger");
    expect(capsKey()).not.toHaveClass("leadk");

    rerender(<KeyboardMap leader={hyperLeader} {...props} hyper />);
    expect(capsKey()).toHaveClass("hyper-trigger", "leadk");
    expect(capsKey()).toHaveAccessibleName(/this leader's key/);
  });
});

describe("KeyboardMap's keyboard picker", () => {
  beforeEach(() => localStorage.clear());

  const cols = () => screen.getByRole("group", { name: "Keys in this menu" }).style.getPropertyValue("--cols");
  const rows = () => screen.getByRole("group", { name: "Keys in this menu" }).style.getPropertyValue("--rows");

  it("shows the full-size keyboard until another is picked, and remembers the pick", () => {
    show();
    const chip = screen.getByRole("button", { name: "Keyboard: Magic Keyboard with Numeric Keypad" });
    expect(chip).toHaveAttribute("aria-expanded", "false");
    // The button keeps a short name so the map's header stays on one row; the menu has the full one.
    expect(chip).toHaveTextContent(/^Magic Keyboard \+ Keypad$/);
    expect(cols()).toBe("22.5");
    expect(rows()).toBe("6.5");
    fireEvent.click(chip);
    const menu = screen.getByRole("menu", { name: "Keyboard" });
    expect(menu).toHaveTextContent("Keyboards for macOS");
    const options = within(menu).getAllByRole("menuitemradio");
    expect(options.map((option) => option.textContent)).toEqual([
      "MacBook keyboardBuilt in, with Touch ID",
      "Magic KeyboardFunction row, arrows and navigation keys",
      "Magic Keyboard with Numeric KeypadF1 to F19, navigation keys and keypad",
    ]);
    expect(options[2]).toHaveAttribute("aria-checked", "true");
    expect(options[2].querySelector(".kb-tick")).toBeInTheDocument();
    expect(options[2]).toHaveFocus();
    fireEvent.click(options[0]);
    expect(screen.queryByRole("menu", { name: "Keyboard" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Keyboard: MacBook keyboard" })).toHaveFocus();
    expect(cols()).toBe("15");
    expect(rows()).toBe("5.95");
    expect(screen.getByRole("button", { name: "Keyboard: MacBook keyboard" })).toHaveTextContent(/^MacBook keyboard$/);
    expect(setting("keyboard")).toBe("macbook");
    const keys = screen.getByRole("group", { name: "Keys in this menu" });
    expect(within(keys).getByRole("button", { name: /^Touch ID,/ })).toBeDisabled();
    expect(within(keys).getByRole("button", { name: "Up Arrow, free" })).toHaveClass("short");
    expect(within(keys).queryByRole("button", { name: /^Numpad 5,/ })).not.toBeInTheDocument();
  });

  it("reads the remembered keyboard, and lists a key the keyboard lacks under Other keys", () => {
    resetSettings({ keyboard: "magic" });
    show({ leader: { ...main, items: [named("Numpad5", "Numpad five")] } });
    expect(screen.getByRole("button", { name: "Keyboard: Magic Keyboard" })).toBeInTheDocument();
    expect(cols()).toBe("18.25");
    expect(screen.getByText("Other keys")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Numpad 5, Launch, Numpad five" })).toBeInTheDocument();
  });

  it("falls back to full size for a keyboard another platform offers", () => {
    resetSettings({ keyboard: "macbook" });
    render(
      <HostContext.Provider value={{ platform: "linux", wayland: false }}>
        <KeyboardMap leader={main} leaders={[main]} path={[]} selectedKey={null} adding={null} direction={0} onPath={vi.fn()} onSelect={vi.fn()} onOpen={vi.fn()} onFree={vi.fn()} onAdd={vi.fn()} onLeader={vi.fn()} />
      </HostContext.Provider>,
    );
    fireEvent.click(screen.getByRole("button", { name: "Keyboard: Full size" }));
    const menu = screen.getByRole("menu", { name: "Keyboard" });
    expect(menu).toHaveTextContent("Keyboards for Linux");
    expect(within(menu).getAllByRole("menuitemradio").map((option) => option.querySelector("b")?.textContent)).toEqual(["Laptop", "Tenkeyless", "Full size"]);
    fireEvent.click(within(menu).getByRole("menuitemradio", { name: /^Laptop/ }));
    const keys = screen.getByRole("group", { name: "Keys in this menu" });
    expect(cols()).toBe("15");
    expect(within(keys).getByRole("button", { name: "Insert, free" })).toBeInTheDocument();
    expect(within(keys).queryByRole("button", { name: "Home, free" })).not.toBeInTheDocument();
  });

  it("moves through the keyboards with the arrow keys and closes on Escape or a click elsewhere", () => {
    show();
    const chip = screen.getByRole("button", { name: /^Keyboard:/ });
    fireEvent.click(chip);
    const menu = screen.getByRole("menu", { name: "Keyboard" });
    const options = within(menu).getAllByRole("menuitemradio");
    fireEvent.keyDown(menu, { key: "ArrowDown" });
    expect(options[0]).toHaveFocus();
    fireEvent.keyDown(menu, { key: "ArrowUp" });
    expect(options[2]).toHaveFocus();
    fireEvent.keyDown(menu, { key: "Enter" });
    expect(menu).toBeInTheDocument();
    fireEvent.keyDown(menu, { key: "Escape" });
    expect(screen.queryByRole("menu", { name: "Keyboard" })).not.toBeInTheDocument();
    expect(chip).toHaveFocus();
    fireEvent.click(chip);
    fireEvent.pointerDown(within(screen.getByRole("menu", { name: "Keyboard" })).getAllByRole("menuitemradio")[0]);
    expect(screen.getByRole("menu", { name: "Keyboard" })).toBeInTheDocument();
    fireEvent.pointerDown(document.body);
    expect(screen.queryByRole("menu", { name: "Keyboard" })).not.toBeInTheDocument();
    expect(setting("keyboard")).toBeUndefined();
  });

  it("drags a key onto a free key or another key, and lets a drop not select", () => {
    const onMoveKey = vi.fn();
    const { onSelect } = show({ onMoveKey });
    const slackKey = screen.getByRole("button", { name: "A, App, Slack" });
    const free = screen.getByRole("button", { name: "B, free" });
    const at = vi.fn<(x: number, y: number) => Element | null>(() => free);
    document.elementFromPoint = at;
    fireEvent.pointerDown(slackKey, { button: 0, isPrimary: true, clientX: 10, clientY: 10, pointerId: 1 });
    // A small wobble is still a click.
    fireEvent.pointerMove(window, { clientX: 12, clientY: 11, pointerId: 1 });
    expect(slackKey).not.toHaveClass("lifted");
    fireEvent.pointerMove(window, { clientX: 60, clientY: 10, pointerId: 1 });
    expect(slackKey).toHaveClass("lifted");
    expect(free).toHaveClass("drop-to");
    fireEvent.pointerUp(window, { clientX: 60, clientY: 10, pointerId: 1 });
    fireEvent.click(slackKey);
    expect(onMoveKey).toHaveBeenCalledWith("a", "b");
    expect(onSelect).not.toHaveBeenCalled();
    expect(slackKey).not.toHaveClass("lifted");

    // Over a set key, the drop swaps; Escape cancels.
    const notesKey = screen.getByRole("button", { name: "F, Folder, Notes" });
    at.mockReturnValue(notesKey);
    fireEvent.pointerDown(slackKey, { button: 0, isPrimary: true, clientX: 10, clientY: 10, pointerId: 1 });
    fireEvent.pointerMove(window, { clientX: 80, clientY: 10, pointerId: 1 });
    expect(notesKey).toHaveClass("swap-to");
    fireEvent.keyDown(window, { key: "Escape" });
    expect(slackKey).not.toHaveClass("lifted");
    fireEvent.pointerUp(window, { clientX: 80, clientY: 10, pointerId: 1 });
    expect(onMoveKey).toHaveBeenCalledTimes(1);
  });

  it("keeps a still press a click, and moves nothing on a cancelled drag or another pointer", () => {
    const onMoveKey = vi.fn();
    const { onSelect } = show({ onMoveKey });
    const slackKey = screen.getByRole("button", { name: "A, App, Slack" });
    const free = screen.getByRole("button", { name: "B, free" });
    document.elementFromPoint = () => free;
    // A press and release in place is an ordinary click.
    fireEvent.pointerDown(slackKey, { button: 0, isPrimary: true, clientX: 10, clientY: 10, pointerId: 1 });
    fireEvent.pointerUp(window, { clientX: 10, clientY: 10, pointerId: 1 });
    fireEvent.click(slackKey);
    expect(onSelect).toHaveBeenCalledWith("a");
    // Another pointer, a secondary button and a cancelled drag move nothing.
    fireEvent.pointerDown(slackKey, { button: 2, isPrimary: true, clientX: 10, clientY: 10, pointerId: 1 });
    fireEvent.pointerMove(window, { clientX: 60, clientY: 10, pointerId: 1 });
    expect(slackKey).not.toHaveClass("lifted");
    fireEvent.pointerDown(slackKey, { button: 0, isPrimary: true, clientX: 10, clientY: 10, pointerId: 1 });
    fireEvent.pointerMove(window, { clientX: 60, clientY: 10, pointerId: 2 });
    fireEvent.pointerUp(window, { clientX: 60, clientY: 10, pointerId: 2 });
    expect(slackKey).not.toHaveClass("lifted");
    fireEvent.pointerMove(window, { clientX: 60, clientY: 10, pointerId: 1 });
    expect(slackKey).toHaveClass("lifted");
    fireEvent.pointerCancel(window, { clientX: 60, clientY: 10, pointerId: 1 });
    expect(slackKey).not.toHaveClass("lifted");
    // Dropping a key on itself, or where no key is, moves nothing.
    document.elementFromPoint = () => slackKey;
    fireEvent.pointerDown(slackKey, { button: 0, isPrimary: true, clientX: 10, clientY: 10, pointerId: 1 });
    fireEvent.pointerMove(window, { clientX: 60, clientY: 10, pointerId: 1 });
    fireEvent.pointerUp(window, { clientX: 60, clientY: 10, pointerId: 1 });
    document.elementFromPoint = () => null;
    fireEvent.pointerDown(slackKey, { button: 0, isPrimary: true, clientX: 10, clientY: 10, pointerId: 1 });
    fireEvent.pointerMove(window, { clientX: 60, clientY: 10, pointerId: 1 });
    fireEvent.pointerUp(window, { clientX: 60, clientY: 10, pointerId: 1 });
    expect(onMoveKey).not.toHaveBeenCalled();
  });

  it("offers the copied key on a free key, and copies, cuts and pastes from the keyboard", () => {
    const onCopy = vi.fn();
    const onCut = vi.fn();
    const onPaste = vi.fn();
    const { rerender } = show({ onCopy, onCut, onPaste });
    // Nothing selected and nothing copied: the shortcuts do nothing.
    fireEvent.keyDown(window, { key: "c", metaKey: true });
    fireEvent.keyDown(window, { key: "v", metaKey: true });
    expect(onCopy).not.toHaveBeenCalled();
    expect(onPaste).not.toHaveBeenCalled();

    const props = { leader: main, leaders: [main, other], path: [], direction: 0, onPath: vi.fn(), onSelect: vi.fn(), onOpen: vi.fn(), onFree: vi.fn(), onAdd: vi.fn(), onLeader: vi.fn(), onCopy, onCut, onPaste };
    rerender(<KeyboardMap {...props} selectedKey="a" adding="b" clipboard={notes} />);
    fireEvent.keyDown(window, { key: "c", metaKey: true });
    fireEvent.keyDown(window, { key: "x", metaKey: true });
    expect(onCopy).toHaveBeenCalledWith("a");
    expect(onCut).toHaveBeenCalledWith("a");
    const menu = screen.getByRole("menu", { name: "Add on b" });
    fireEvent.click(within(menu).getByRole("menuitem", { name: "Paste Notes" }));
    fireEvent.keyDown(window, { key: "v", metaKey: true });
    expect(onPaste.mock.calls).toEqual([["b"], ["b"]]);
    // Typing in a field keeps the system's own copy and paste.
    const field = document.createElement("input");
    document.body.append(field);
    fireEvent.keyDown(field, { key: "v", metaKey: true });
    field.remove();
    expect(onPaste).toHaveBeenCalledTimes(2);
    expect(screen.queryByRole("group", { name: "Key tools" })).not.toBeInTheDocument();
  });

  it("copies, cuts, pastes over and deletes a key from its right-click menu, and adds from a free key's", () => {
    const onCopy = vi.fn();
    const onCut = vi.fn();
    const onPaste = vi.fn();
    const onDelete = vi.fn();
    const { onSelect, onFree, onOpen, rerender } = show({ onCopy, onCut, onPaste, onDelete });
    const slackKey = screen.getByRole("button", { name: "A, App, Slack" });
    fireEvent.contextMenu(slackKey, { clientX: 40, clientY: 50 });
    expect(onSelect).toHaveBeenCalledWith("a");
    let menu = screen.getByRole("menu", { name: "Key a" });
    expect(within(menu).getByRole("menuitem", { name: /Copy/ })).toHaveFocus();
    // Nothing copied yet: Paste waits for a copy.
    expect(within(menu).getByRole("menuitem", { name: "Paste" })).toBeDisabled();
    expect(within(menu).queryByRole("menuitem", { name: /Open menu/ })).not.toBeInTheDocument();
    fireEvent.click(within(menu).getByRole("menuitem", { name: /Copy/ }));
    expect(onCopy).toHaveBeenCalledWith("a");
    expect(screen.queryByRole("menu", { name: "Key a" })).not.toBeInTheDocument();

    fireEvent.contextMenu(slackKey);
    fireEvent.click(within(screen.getByRole("menu", { name: "Key a" })).getByRole("menuitem", { name: /Cut/ }));
    expect(onCut).toHaveBeenCalledWith("a");
    fireEvent.contextMenu(slackKey);
    fireEvent.click(within(screen.getByRole("menu", { name: "Key a" })).getByRole("menuitem", { name: "Delete" }));
    expect(onDelete).toHaveBeenCalledWith("a");

    const props = { leader: main, leaders: [main, other], path: [], selectedKey: null, adding: null, direction: 0, onPath: vi.fn(), onSelect, onOpen, onFree, onAdd: vi.fn(), onLeader: vi.fn(), onCopy, onCut, onPaste, onDelete };
    rerender(<KeyboardMap {...props} clipboard={notes} />);
    fireEvent.contextMenu(slackKey);
    fireEvent.click(within(screen.getByRole("menu", { name: "Key a" })).getByRole("menuitem", { name: "Paste Notes" }));
    expect(onPaste).toHaveBeenCalledWith("a");

    fireEvent.contextMenu(screen.getByRole("button", { name: "M, Menu, Tools" }));
    menu = screen.getByRole("menu", { name: "Key m" });
    fireEvent.click(within(menu).getByRole("menuitem", { name: /Open menu/ }));
    expect(onOpen).toHaveBeenCalledWith("m");

    // Escape and a click elsewhere close it.
    fireEvent.contextMenu(slackKey);
    fireEvent.keyDown(document, { key: "Escape" });
    expect(screen.queryByRole("menu", { name: "Key a" })).not.toBeInTheDocument();
    expect(slackKey).toHaveFocus();
    fireEvent.contextMenu(slackKey);
    fireEvent.pointerDown(document.body);
    expect(screen.queryByRole("menu", { name: "Key a" })).not.toBeInTheDocument();

    fireEvent.contextMenu(screen.getByRole("button", { name: "B, free" }));
    expect(onFree).toHaveBeenLastCalledWith("b");
  });

  it("leaves the system menu alone without clipboard actions", () => {
    const { onSelect } = show();
    fireEvent.contextMenu(screen.getByRole("button", { name: "A, App, Slack" }));
    expect(onSelect).not.toHaveBeenCalled();
    expect(screen.queryByRole("menu")).not.toBeInTheDocument();
  });

  it("floats the add menu above its key when the window has no room below", () => {
    const tall = vi.spyOn(HTMLElement.prototype, "offsetHeight", "get").mockReturnValue(300);
    const rect = vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockReturnValue({ top: 600, bottom: 650, left: 900, right: 950, width: 50, height: 50, x: 900, y: 600, toJSON: () => ({}) });
    show({ adding: "b" });
    const menu = screen.getByRole("menu", { name: "Add on b" });
    expect(menu.parentElement).toBe(document.body);
    expect(menu.style.top).toBe("290px");
    expect(Number.parseFloat(menu.style.left)).toBeLessThanOrEqual(window.innerWidth);
    fireEvent(window, new Event("resize"));
    expect(menu.style.top).toBe("290px");
    tall.mockRestore();
    rect.mockRestore();
  });

  it("names switch, previous bench and reapply bench keys", () => {
    show({
      leader: {
        ...main,
        items: [
          { type: "workspace", key: "s", label: "Work warm", profileId: "desk", mode: "switch" },
          { type: "bench", key: "p", label: "Previous bench", run: "back" },
          { type: "bench", key: "y", label: "Reapply bench", run: "reapply" },
        ],
      },
    });
    const keys = screen.getByRole("group", { name: "Keys in this menu" });
    expect(within(keys).getByRole("button", { name: "S, Switch, Work warm" })).toBeInTheDocument();
    expect(within(keys).getByRole("button", { name: "P, Previous, Previous bench" })).toBeInTheDocument();
    expect(within(keys).getByRole("button", { name: "Y, Reapply, Reapply bench" })).toBeInTheDocument();
  });
});

