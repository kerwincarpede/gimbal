import { act, fireEvent, render, screen, within } from "@testing-library/react";
import { useState } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { HostContext, type Host } from "../app/platform";
import { newShellCommand, type Action, type Platform, type Target } from "../runtime/types";
import { mockCommands } from "../test/mockCommands";
import { forgetInstalledApps } from "./apps";
import type { Health } from "./health";
import Items from "./Items";

const OFF: Target = { type: "unavailable" };

function action(id: string, label: string, targets: Partial<Record<Platform, Target>>): Action {
  return { id, label, targets: { macos: OFF, windows: OFF, linux: OFF, ...targets } };
}

const figma = action("figma", "Figma", { macos: { type: "app", app: { kind: "bundleId", id: "com.figma.Desktop" } } });
const notes = action("notes", "Notes", {
  macos: { type: "folder", path: "~/Notes" },
  windows: { type: "folder", path: "C:\\Notes" },
  linux: { type: "folder", path: "~/Notes" },
});
const docs = action("docs", "Docs", { macos: { type: "url", url: "https://example.com" } });
const ready: Health = { kind: "ok", text: "Ready" };

interface HarnessProps {
  initial: Action[];
  health?: (item: Action) => Health;
  host?: Host;
  onChange?: (items: Action[], options?: { quiet?: boolean }) => void;
  onRemove?: (item: Action) => void;
  onTrust?: () => void;
  empty?: string;
}

/** Holds the items the way the inspector does, so edits show up. */
function Harness({ initial, health = () => ready, host = { platform: "macos", wayland: false }, onChange, onRemove = () => {}, onTrust, empty }: HarnessProps) {
  const [items, setItems] = useState(initial);
  return (
    <HostContext.Provider value={host}>
      <Items
        items={items}
        health={health}
        empty={empty}
        onTrust={onTrust}
        onRemove={onRemove}
        onChange={(next, options) => {
          setItems(next);
          onChange?.(next, options);
        }}
      />
    </HostContext.Provider>
  );
}

function rowLabels(): string[] {
  const list = screen.getByRole("list", { name: "Things to open" });
  return within(list).getAllByRole("listitem").map((row) => row.querySelector("b")?.textContent ?? "");
}

beforeEach(() => {
  forgetInstalledApps();
});

describe("Items", () => {
  it("says how to add something when the list is empty", () => {
    const { unmount } = render(<Harness initial={[]} />);
    expect(screen.getByText("Nothing here yet. Choose Add to pick an app, folder, website or command.")).toBeInTheDocument();
    unmount();
    render(<Harness initial={[]} empty="No apps yet." />);
    expect(screen.getByText("No apps yet.")).toBeInTheDocument();
  });

  it("shows each item's summary and health", () => {
    const health = (item: Action): Health =>
      item.id === "figma" ? { kind: "missing", text: "Not installed on this Mac" } : item.id === "docs" ? { kind: "off", text: "Not set up on macOS" } : ready;
    render(<Harness initial={[figma, notes, action("docs", "Docs", {})]} health={health} />);
    expect(screen.getByText("com.figma.Desktop")).toBeInTheDocument();
    expect(screen.getByText("~/Notes")).toBeInTheDocument();
    expect(screen.getByText("Not set up on macOS")).toBeInTheDocument();
    expect(screen.getByText("Not installed on this Mac")).toBeInTheDocument();
    expect(screen.getByText("Ready")).toBeInTheDocument();
    expect(screen.getByText("Skipped here")).toBeInTheDocument();
    expect(screen.getByText("Not set up on macOS, so it's skipped here.")).toBeInTheDocument();
  });

  it("moves an item with the arrow keys on its grip and announces where it went", () => {
    const onChange = vi.fn();
    render(<Harness initial={[figma, notes, docs]} onChange={onChange} />);

    fireEvent.keyDown(screen.getByRole("button", { name: "Move Figma. Use the arrow keys." }), { key: "ArrowDown" });
    expect(rowLabels()).toEqual(["Notes", "Figma", "Docs"]);
    expect(screen.getByRole("status")).toHaveTextContent("Figma moved to position 2 of 3.");

    fireEvent.keyDown(screen.getByRole("button", { name: "Move Docs. Use the arrow keys." }), { key: "ArrowUp" });
    expect(rowLabels()).toEqual(["Notes", "Docs", "Figma"]);
    expect(screen.getByRole("status")).toHaveTextContent("Docs moved to position 2 of 3.");
    expect(onChange).toHaveBeenCalledTimes(2);
  });

  it("does not move past either end or on other keys", () => {
    const onChange = vi.fn();
    render(<Harness initial={[figma, notes]} onChange={onChange} />);
    fireEvent.keyDown(screen.getByRole("button", { name: "Move Figma. Use the arrow keys." }), { key: "ArrowUp" });
    fireEvent.keyDown(screen.getByRole("button", { name: "Move Notes. Use the arrow keys." }), { key: "ArrowDown" });
    fireEvent.keyDown(screen.getByRole("button", { name: "Move Notes. Use the arrow keys." }), { key: "Enter" });
    expect(onChange).not.toHaveBeenCalled();
    expect(rowLabels()).toEqual(["Figma", "Notes"]);
  });

  it("drags an item to a new place with the pointer", () => {
    const onChange = vi.fn();
    render(<Harness initial={[figma, notes, docs]} onChange={onChange} />);
    const rows = screen.getByRole("list", { name: "Things to open" }).querySelectorAll<HTMLElement>(":scope > [data-k]");
    rows.forEach((row, index) => {
      vi.spyOn(row, "getBoundingClientRect").mockReturnValue(new DOMRect(0, index * 40, 300, 40));
    });
    const grip = screen.getByRole("button", { name: "Move Figma. Use the arrow keys." });

    fireEvent.pointerDown(grip, { button: 0, pointerId: 1 });
    expect(grip.closest("li")).toHaveClass("dragging");
    // Below the middle of Notes but above the middle of Docs: Figma goes second.
    fireEvent.pointerMove(grip, { clientY: 70 });
    expect(rowLabels()).toEqual(["Notes", "Figma", "Docs"]);
    expect(onChange).not.toHaveBeenCalled();
    fireEvent.pointerUp(grip);

    expect(onChange).toHaveBeenCalledWith([notes, figma, docs], undefined);
    expect(screen.getByRole("button", { name: "Move Figma. Use the arrow keys." }).closest("li")).not.toHaveClass("dragging");
  });

  it("drags past the last row to the end, and changes nothing when dropped in place", () => {
    const onChange = vi.fn();
    render(<Harness initial={[figma, notes]} onChange={onChange} />);
    const rows = screen.getByRole("list", { name: "Things to open" }).querySelectorAll<HTMLElement>(":scope > [data-k]");
    rows.forEach((row, index) => {
      vi.spyOn(row, "getBoundingClientRect").mockReturnValue(new DOMRect(0, index * 40, 300, 40));
    });
    const grip = screen.getByRole("button", { name: "Move Figma. Use the arrow keys." });

    // A move without a drag, and a right click, do nothing.
    fireEvent.pointerMove(grip, { clientY: 500 });
    fireEvent.pointerUp(grip);
    fireEvent.pointerDown(grip, { button: 2 });
    fireEvent.pointerMove(grip, { clientY: 500 });
    expect(rowLabels()).toEqual(["Figma", "Notes"]);

    fireEvent.pointerDown(grip, { button: 0 });
    fireEvent.pointerMove(grip, { clientY: 500 });
    expect(rowLabels()).toEqual(["Notes", "Figma"]);
    fireEvent.pointerMove(grip, { clientY: 5 });
    expect(rowLabels()).toEqual(["Figma", "Notes"]);
    fireEvent.pointerCancel(grip);
    expect(onChange).not.toHaveBeenCalled();
  });

  it("removes an item", () => {
    const onRemove = vi.fn();
    render(<Harness initial={[figma, notes]} onRemove={onRemove} />);
    fireEvent.click(screen.getByRole("button", { name: "Remove Notes" }));
    expect(onRemove).toHaveBeenCalledWith(notes);
  });

  it("opens the other computers' fields from Also on…, and renames the item quietly", () => {
    const onChange = vi.fn();
    render(<Harness initial={[notes, docs]} onChange={onChange} />);
    expect(screen.getByRole("button", { name: "Also on other computers for Notes" })).toHaveTextContent("Also on Windows, Linux");
    const toggle = screen.getByRole("button", { name: "Also on other computers for Docs" });
    expect(toggle).toHaveTextContent("Also on…");
    expect(toggle).toHaveAttribute("aria-expanded", "false");

    fireEvent.click(toggle);
    const hide = screen.getByRole("button", { name: "Hide other computers for Docs" });
    expect(hide).toHaveAttribute("aria-expanded", "true");
    expect(hide).toHaveTextContent("Hide");
    expect(screen.getByLabelText("macOS (this computer)")).toHaveValue("url");
    expect(screen.getByLabelText("Windows")).toHaveValue("unavailable");
    expect(screen.getByLabelText("Linux")).toHaveValue("unavailable");

    fireEvent.change(screen.getByLabelText("Name"), { target: { value: "Team docs" } });
    expect(onChange).toHaveBeenLastCalledWith([notes, { ...docs, label: "Team docs" }], { quiet: true });

    fireEvent.change(screen.getByLabelText("Windows"), { target: { value: "url" } });
    expect(onChange).toHaveBeenLastCalledWith(
      [notes, { ...docs, label: "Team docs", targets: { ...docs.targets, windows: { type: "url", url: "" } } }],
      { quiet: true },
    );
    expect(screen.getByRole("button", { name: "Hide other computers for Team docs" })).toHaveTextContent("Hide");

    fireEvent.click(screen.getByRole("button", { name: "Hide other computers for Team docs" }));
    expect(screen.queryByLabelText("Name")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Also on other computers for Team docs" })).toHaveTextContent("Also on Windows");
  });

  it("sets up an item that is skipped here", () => {
    render(<Harness initial={[action("docs", "Docs", {})]} health={() => ({ kind: "off", text: "Not set up on macOS" })} />);
    fireEvent.click(screen.getByRole("button", { name: "Set it up" }));
    expect(screen.queryByRole("button", { name: "Set it up" })).not.toBeInTheDocument();
    expect(screen.getByLabelText("macOS (this computer)")).toHaveValue("unavailable");
  });

  it("offers another app when this one isn't installed", async () => {
    const calls = mockCommands({
      workspace_request: ({ request }) => {
        if (request.kind !== "apps") throw new Error(`unexpected ${request.kind}`);
        return [{ name: "Sketch", app: { kind: "bundleId", id: "com.bohemiancoding.sketch3" } }];
      },
    });
    const onChange = vi.fn();
    render(<Harness initial={[figma]} onChange={onChange} health={() => ({ kind: "missing", text: "Not installed on this Mac" })} />);
    expect(screen.getByText("Figma isn't installed on this Mac. Gimbal skips it when you launch.")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Choose another app" }));
    expect(screen.queryByText(/isn't installed/)).not.toBeInTheDocument();
    expect(screen.getByText("Choose another app")).toBeInTheDocument();
    fireEvent.click(await screen.findByText("Sketch"));

    expect(onChange).toHaveBeenCalledWith(
      [{ ...figma, label: "Sketch", targets: { ...figma.targets, macos: { type: "app", app: { kind: "bundleId", id: "com.bohemiancoding.sketch3" } } } }],
      { quiet: false },
    );
    expect(screen.queryByLabelText("Search apps")).not.toBeInTheDocument();
    expect(calls.map(({ payload }) => payload)).toEqual([{ request: { kind: "apps" } }]);
  });

  it("closes the app picker, and removes the missing app from its warning", async () => {
    mockCommands({ workspace_request: () => [] });
    const onRemove = vi.fn();
    render(<Harness initial={[figma]} onRemove={onRemove} health={() => ({ kind: "missing", text: "Not installed on this Mac" })} />);
    fireEvent.click(screen.getByRole("button", { name: "Choose another app" }));
    await screen.findByText("Gimbal couldn't list the apps here. Enter an app ID by hand.");
    fireEvent.click(screen.getByRole("button", { name: "Close" }));
    expect(screen.getByText("Figma isn't installed on this Mac. Gimbal skips it when you launch.")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Remove" }));
    expect(onRemove).toHaveBeenCalledWith(figma);
  });

  it("uses this computer's name and platform from the host", () => {
    const app = action("code", "Code", { windows: { type: "app", app: { kind: "exe", path: "C:\\Code.exe" } } });
    render(<Harness initial={[app]} host={{ platform: "windows", wayland: false }} health={() => ({ kind: "missing", text: "Not installed on this PC" })} />);
    expect(screen.getByText("Code isn't installed on this PC. Gimbal skips it when you launch.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Also on other computers for Code" })).toHaveTextContent("Also on…");
  });

  it("shows a command's trust and reports when it becomes trusted", async () => {
    const command = newShellCommand("make dev");
    const calls = mockCommands({
      runtime_request: ({ request }) => {
        if (request.kind === "isTrusted") return false;
        if (request.kind === "setTrust") return request.trusted;
        throw new Error(`unexpected ${request.kind}`);
      },
    });
    const onTrust = vi.fn();
    render(
      <Harness
        initial={[action("dev", "Dev server", { macos: { type: "command", command: { ...command, cwd: "~/app" } } })]}
        health={() => ({ kind: "untrusted", text: "Not trusted yet" })}
        onTrust={onTrust}
      />,
    );
    expect(screen.getByText("make dev · in ~/app")).toBeInTheDocument();
    expect(screen.getAllByText("Not trusted yet")).toHaveLength(1);
    await act(async () => {});
    expect(onTrust).toHaveBeenCalledTimes(1);

    fireEvent.click(screen.getByRole("switch", { name: "Trust this command" }));
    expect(await screen.findByText("Trusted.")).toBeInTheDocument();
    expect(onTrust).toHaveBeenCalledTimes(2);
    expect(calls.map(({ payload }) => payload)).toContainEqual({ request: { kind: "setTrust", command: { ...command, cwd: "~/app" }, trusted: true } });
  });

  it("does not need a trust callback", async () => {
    mockCommands({ runtime_request: () => true });
    render(<Harness initial={[action("dev", "Dev", { macos: { type: "command", command: newShellCommand("make") } })]} />);
    expect(await screen.findByText("Trusted.")).toBeInTheDocument();
  });
});
