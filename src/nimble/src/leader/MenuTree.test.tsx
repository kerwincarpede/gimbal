import { fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { HostContext } from "../app/platform";
import { unavailableTargets } from "../runtime/types";
import type { Profile } from "../workspace/api";
import MenuTree from "./MenuTree";
import type { Leader, MenuItem } from "./types";

const slack: MenuItem = {
  type: "action",
  key: "a",
  action: { id: "slack", label: "Slack", targets: { ...unavailableTargets(), macos: { type: "folder", path: "~/Slack" } } },
};
const winOnly: MenuItem = {
  type: "action",
  key: "b",
  action: { id: "paint", label: "Paint", targets: { ...unavailableTargets(), windows: { type: "url", url: "https://example.com" } } },
};
const tools: MenuItem = {
  type: "submenu",
  key: "m",
  label: "Tools",
  items: [
    { type: "workspace", key: "x", label: "Desk", profileId: "desk", mode: "activate" },
    { type: "workspace", key: "y", label: "Lost", profileId: "gone", mode: "restore" },
  ],
};
const one: MenuItem = { type: "submenu", key: "o", label: "One", items: [{ type: "submenu", key: "e", label: "Empty", items: [] }] };

const leader: Leader = {
  id: "main",
  name: "Main",
  trigger: { key: "MetaRight", mode: "tap", holdMs: 300 },
  helpMode: "delayed",
  helpDelayMs: 2000,
  items: [slack, winOnly, tools, one],
};
const profiles: Profile[] = [{ id: "desk", name: "Desk work", items: [] }];

function show(props: Partial<Parameters<typeof MenuTree>[0]> = {}) {
  const handlers = { onSelect: vi.fn(), onToggle: vi.fn(), onMove: vi.fn() };
  const view = render(<MenuTree leader={leader} profiles={profiles} selected={null} collapsed={new Set()} {...handlers} {...props} />);
  return { ...handlers, ...view };
}

const row = (label: string) => screen.getByRole("button", { name: label }).closest(".node") as HTMLElement;

describe("MenuTree", () => {
  afterEach(() => vi.restoreAllMocks());

  it("lists each item with a quiet summary of what it does", () => {
    show();
    expect(row("Leader key")).toHaveTextContent("Right ⌘Leader keyTap Right ⌘ on its own to open this menu, then press a key below.");
    expect(row("Slack")).toHaveTextContent("~/Slack");
    expect(row("Paint")).toHaveTextContent("Not set up here");
    expect(row("Tools")).toHaveTextContent("2 items");
    expect(row("One")).toHaveTextContent("1 item");
    expect(row("Desk")).toHaveTextContent("Desk work");
    expect(row("Lost")).toHaveTextContent("Missing Bench");
    expect(row("Empty")).toHaveTextContent("0 items");
  });

  it("shows switch, back and reapply bench rows", () => {
    show({
      leader: {
        ...leader,
        items: [
          { type: "workspace", key: "s", label: "Warm", profileId: "desk", mode: "switch" },
          { type: "bench", key: "b", label: "Back", run: "back" },
          { type: "bench", key: "r", label: "Reapply", run: "reapply" },
        ],
      },
    });
    expect(row("Warm")).toHaveTextContent("Desk work");
    expect(row("Back")).toHaveTextContent("Previous Bench");
    expect(row("Reapply")).toHaveTextContent("Current Bench");
  });

  it("selects the root or an item from its label or its row", () => {
    const { onSelect } = show({ selected: "root" });
    expect(screen.getByRole("button", { name: "Leader key" })).toHaveAttribute("aria-current", "true");
    fireEvent.click(screen.getByRole("button", { name: "Leader key" }));
    expect(onSelect).toHaveBeenLastCalledWith("root");
    fireEvent.click(row("Leader key"));
    expect(onSelect).toHaveBeenLastCalledWith("root");
    fireEvent.click(screen.getByRole("button", { name: "Desk" }));
    expect(onSelect).toHaveBeenLastCalledWith(["m", "x"]);
    fireEvent.click(row("Slack"));
    expect(onSelect).toHaveBeenLastCalledWith(["a"]);
    expect(onSelect).toHaveBeenCalledTimes(4);
  });

  it("marks the selected item", () => {
    show({ selected: ["m", "y"] });
    expect(screen.getByRole("button", { name: "Lost" })).toHaveAttribute("aria-current", "true");
    expect(screen.getByRole("button", { name: "Desk" })).not.toHaveAttribute("aria-current");
    expect(screen.getByRole("button", { name: "Leader key" })).not.toHaveAttribute("aria-current");
  });

  it("collapses and expands a menu", () => {
    const { onToggle } = show({ collapsed: new Set([JSON.stringify(["o"])]) });
    const toolsCaret = screen.getByRole("button", { name: "Collapse Tools" });
    expect(toolsCaret).toHaveAttribute("aria-expanded", "true");
    fireEvent.click(toolsCaret);
    expect(onToggle).toHaveBeenCalledWith(["m"]);
    expect(screen.getByRole("button", { name: "Expand One" })).toHaveAttribute("aria-expanded", "false");
    expect(screen.queryByRole("button", { name: "Empty" })).not.toBeInTheDocument();
  });

  it("moves an item up or down with the arrow keys on its grip", () => {
    const { onMove, onSelect } = show();
    fireEvent.keyDown(screen.getByRole("button", { name: "Move Paint. Use the arrow keys." }), { key: "ArrowUp" });
    expect(onMove).toHaveBeenLastCalledWith(["b"], { menu: [], index: 0 });
    fireEvent.keyDown(screen.getByRole("button", { name: "Move Desk. Use the arrow keys." }), { key: "ArrowDown" });
    expect(onMove).toHaveBeenLastCalledWith(["m", "x"], { menu: ["m"], index: 2 });
    fireEvent.keyDown(screen.getByRole("button", { name: "Move Slack. Use the arrow keys." }), { key: "ArrowUp" });
    fireEvent.keyDown(screen.getByRole("button", { name: "Move Lost. Use the arrow keys." }), { key: "ArrowDown" });
    fireEvent.keyDown(screen.getByRole("button", { name: "Move Lost. Use the arrow keys." }), { key: "Enter" });
    expect(onMove).toHaveBeenCalledTimes(2);
    fireEvent.click(screen.getByRole("button", { name: "Move Lost. Use the arrow keys." }));
    expect(onSelect).not.toHaveBeenCalled();
  });

  it("warns once about two items on one key", () => {
    const twin: MenuItem = { ...slack, action: { ...slack.action, id: "twin", label: "Twin" } };
    show({ leader: { ...leader, items: [slack, twin, winOnly] } });
    expect(screen.getByRole("alert")).toHaveTextContent("Two items in this menu use a. Give one of them another key.");
    expect(within(row("Twin")).getByText("a")).toHaveAttribute("title", "Another item in this menu uses this key");
  });

  it("shows ? for an item with no key yet", () => {
    show({ leader: { ...leader, items: [{ ...slack, key: "" }] } });
    expect(within(row("Slack")).getByText("?")).toBeInTheDocument();
  });

  it("leads with the Hyper key and says how to use it", () => {
    show({ leader: { ...leader, trigger: { ...leader.trigger, mode: "hyper" } }, hyperKey: "⇪ Caps Lock" });
    expect(row("Hyper key")).toHaveTextContent("⇪ Caps LockHyper keyHold ⇪ Caps Lock and press a key below to run its shortcut or open its menu.");
  });

  it("says how to give a leader a key when it has none", () => {
    show({ leader: { ...leader, trigger: { ...leader.trigger, key: "" } } });
    expect(row("Leader key")).toHaveTextContent("—Leader keyGive this leader a key to open its menu.");
  });

  it("summarises for this platform", () => {
    render(
      <HostContext.Provider value={{ platform: "windows", wayland: false }}>
        <MenuTree leader={leader} profiles={profiles} selected={null} collapsed={new Set()} onSelect={vi.fn()} onToggle={vi.fn()} onMove={vi.fn()} />
      </HostContext.Provider>,
    );
    expect(row("Paint")).toHaveTextContent("https://example.com");
    expect(row("Slack")).toHaveTextContent("Not set up here");
    expect(row("Leader key")).toHaveTextContent("Tap Right Win on its own");
  });

  describe("dragging", () => {
    // jsdom has no layout, so each row stands 20 px tall in document order.
    function layout() {
      vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
        const rows = [...document.querySelectorAll(".node[data-path]")];
        const top = rows.indexOf(this) * 20;
        return { top, bottom: top + 20, height: 20, left: 0, right: 100, width: 100, x: 0, y: top, toJSON: () => ({}) };
      });
    }
    const grip = (label: string) => screen.getByRole("button", { name: `Move ${label}. Use the arrow keys.` });

    // Rows: a 0–20, b 20–40, m 40–60, x 60–80, y 80–100, o 100–120, e 120–140.
    it("drops an item after another", () => {
      const { onMove } = show();
      layout();
      fireEvent.pointerDown(grip("Slack"), { button: 0, pointerId: 1 });
      expect(row("Slack").closest("li")).toHaveClass("dragging");
      fireEvent.pointerMove(grip("Slack"), { clientY: 35 });
      expect(row("Paint")).not.toHaveClass("drop-before");
      fireEvent.pointerMove(grip("Slack"), { clientY: 25 });
      expect(row("Paint")).toHaveClass("drop-before");
      fireEvent.pointerUp(grip("Slack"));
      expect(onMove).toHaveBeenCalledWith(["a"], { menu: [], index: 1 });
      expect(row("Slack").closest("li")).not.toHaveClass("dragging");
    });

    it("drops into a menu from the middle of its row, or after the last item", () => {
      const { onMove } = show();
      layout();
      fireEvent.pointerDown(grip("Slack"), { button: 0, pointerId: 1 });
      fireEvent.pointerMove(grip("Slack"), { clientY: 50 });
      expect(row("Tools")).toHaveClass("drop-into");
      fireEvent.pointerUp(grip("Slack"));
      expect(onMove).toHaveBeenLastCalledWith(["a"], { menu: ["m"], index: 2 });

      fireEvent.pointerDown(grip("Desk"), { button: 0, pointerId: 1 });
      fireEvent.pointerMove(grip("Desk"), { clientY: 95 });
      expect(row("Lost")).toHaveClass("drop-after");
      fireEvent.pointerUp(grip("Desk"));
      expect(onMove).toHaveBeenLastCalledWith(["m", "x"], { menu: ["m"], index: 2 });
    });

    it("drops nothing outside the rows, on cancel or with another button", () => {
      const { onMove } = show();
      layout();
      fireEvent.pointerDown(grip("Slack"), { button: 0, pointerId: 1 });
      fireEvent.pointerMove(grip("Slack"), { clientY: 500 });
      fireEvent.pointerUp(grip("Slack"));

      fireEvent.pointerDown(grip("Slack"), { button: 0, pointerId: 1 });
      fireEvent.pointerMove(grip("Slack"), { clientY: 25 });
      fireEvent.pointerCancel(grip("Slack"));
      fireEvent.pointerUp(grip("Slack"));

      fireEvent.pointerDown(grip("Slack"), { button: 2, pointerId: 1 });
      fireEvent.pointerMove(grip("Slack"), { clientY: 25 });
      fireEvent.pointerUp(grip("Slack"));
      expect(onMove).not.toHaveBeenCalled();
    });
  });
});
