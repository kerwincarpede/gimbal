import { fireEvent, render, screen, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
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

const main: Leader = {
  id: "main",
  name: "Main",
  trigger: { key: "MetaRight", mode: "tap", holdMs: 300 },
  helpMode: "delayed",
  helpDelayMs: 2000,
  items: [slack, notes, tools, comma],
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
    expect(screen.getByText("Other keys")).toBeInTheDocument();
    expect(within(keys).getByRole("button", { name: ",, Workspace, Desk" })).toBeInTheDocument();
    expect(screen.getByLabelText("Colours")).toHaveTextContent("Rearrange");
    expect(screen.queryByText(/or a breadcrumb goes up/)).not.toBeInTheDocument();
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
});
