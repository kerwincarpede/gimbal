import { fireEvent, render, screen, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { HostContext } from "../app/platform";
import type { Platform } from "../runtime/types";
import type { WorkspaceSnapshot } from "./api";
import WorkspaceDialog, { type WorkspaceDialogue } from "./WorkspaceDialog";
import { bindDigit, chordsFor, freeDigits } from "./keyBindings";

const snapshot: WorkspaceSnapshot = {
  folder: "/n", revision: "r1", problem: null, notice: null, upgraded: false, upgradeError: null, benches: [], overlay: "",
  workspaces: [{ name: "Code", color: null, display: "", enter: [], leave: [], keys: [], benches: [], commands: [] }],
  tiling: { shortcuts: { direct: { "Alt+1": "workspace-switch Code", "Alt+Shift+1": "workspace-send Code" } } }, leaderKeys: [],
  status: { ownership: "manager", displays: [
    { id: "B", name: "Built-in", primary: true, workArea: { x: 0, y: 0, width: 1512, height: 945 } },
    { id: "D", name: "DELL", primary: false, workArea: { x: 1512, y: 0, width: 1080, height: 1920 } },
  ] },
};

function open(dialogue: WorkspaceDialogue = { kind: "create" }, platform: Platform = "macos") {
  const onSave = vi.fn();
  const onKeys = vi.fn();
  const onClose = vi.fn();
  render(<HostContext.Provider value={{ platform, wayland: false }}>
    <WorkspaceDialog dialogue={dialogue} snapshot={snapshot} saving={false} error={null} onSave={onSave} onKeys={onKeys} onClose={onClose}
      onReload={vi.fn()} onRecover={vi.fn()} />
  </HostContext.Provider>);
  const dialog = screen.getByRole("dialog", { name: "New Workspace" });
  return { onSave, onKeys, onClose, dialog, name: within(dialog).getByRole("textbox", { name: "Name" }) };
}

describe("New Workspace", () => {
  it("fills in the next free number on one screen", () => {
    const { onSave, onKeys, name } = open();
    expect(screen.getByRole("button", { name: "1, in use" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "2" })).toHaveAttribute("aria-pressed", "true");
    fireEvent.change(name, { target: { value: "Mail" } });
    fireEvent.submit(name.closest("form")!);
    expect(onSave).toHaveBeenCalledWith({ kind: "create", name: "Mail", color: null, display: "", position: 1 });
    expect(onKeys).toHaveBeenCalledWith("Mail", "2");
  });

  it("goes step by step through the display cards and one keyboard", () => {
    const { onSave, onKeys, name } = open({ kind: "create", digit: "5" });
    fireEvent.click(screen.getByRole("button", { name: "Step by step…" }));
    expect(screen.getByText("Step 1 of 3 · Name")).toBeInTheDocument();
    expect(name).toHaveFocus();
    expect(screen.queryByLabelText("Place it")).toBeNull();
    expect(screen.getByRole("button", { name: "Next" })).toBeDisabled();
    fireEvent.change(name, { target: { value: "Design" } });
    fireEvent.submit(name.closest("form")!);
    expect(screen.getByText("Step 2 of 3 · Display and place")).toBeInTheDocument();
    expect(screen.getByRole("radio", { name: /Main display/ })).toHaveFocus();
    expect(screen.getByLabelText("Place it")).toHaveValue("1");
    fireEvent.click(screen.getByRole("radio", { name: /DELL/ }));
    fireEvent.click(screen.getByRole("button", { name: "Back" }));
    expect(screen.getByRole("textbox", { name: "Name" })).toHaveValue("Design");
    fireEvent.submit(screen.getByRole("textbox", { name: "Name" }).closest("form")!);
    fireEvent.submit(document.querySelector("form")!);
    expect(screen.getByText("Step 3 of 3 · Keys")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "5" })).toHaveAttribute("aria-pressed", "true");
    fireEvent.click(screen.getByRole("checkbox", { name: "No keys for now" }));
    expect(onSave).not.toHaveBeenCalled();
    fireEvent.submit(document.querySelector("form")!);
    expect(onSave).toHaveBeenCalledWith({ kind: "create", name: "Design", color: null, display: "DELL", position: 1 });
    expect(onKeys).not.toHaveBeenCalled();
  });

  it("goes back to one page from the first step, keeping what was typed", () => {
    const { name } = open();
    fireEvent.click(screen.getByRole("button", { name: "Step by step…" }));
    fireEvent.change(name, { target: { value: "Notes" } });
    fireEvent.click(screen.getByRole("button", { name: "All on one page" }));
    expect(screen.queryByText(/Step 1 of/)).toBeNull();
    expect(screen.getByRole("textbox", { name: "Name" })).toHaveValue("Notes");
    expect(screen.getByRole("textbox", { name: "Name" })).toHaveFocus();
    expect(screen.getByRole("button", { name: "1, in use" })).toHaveAttribute("title", "In use");
  });

  it("suggests names that aren't taken and offers key 0", () => {
    const { name } = open();
    const suggested = within(screen.getByRole("group", { name: "Suggested names" }));
    expect(suggested.queryByRole("button", { name: "Code" })).toBeNull();
    fireEvent.click(suggested.getByRole("button", { name: "Web" }));
    expect(name).toHaveValue("Web");
    expect(screen.queryByRole("group", { name: "Suggested names" })).toBeNull();
    expect(screen.getByRole("button", { name: "0" })).toBeEnabled();
  });

  it("opens with a shelf's display, and Cancel creates nothing", () => {
    const { onSave, onClose } = open({ kind: "create", display: "D" });
    expect(screen.getByLabelText("Display")).toHaveValue("DELL");
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(onClose).toHaveBeenCalled();
    expect(onSave).not.toHaveBeenCalled();
  });

  it("leaves keys out on Windows and Linux", () => {
    const { onSave, onKeys, name } = open({ kind: "create" }, "windows");
    expect(screen.queryByRole("group", { name: "Keys" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Step by step…" }));
    fireEvent.change(name, { target: { value: "Mail" } });
    fireEvent.submit(name.closest("form")!);
    fireEvent.submit(document.querySelector("form")!);
    expect(onSave).toHaveBeenCalled();
    expect(onKeys).not.toHaveBeenCalled();
  });
});

describe("free digits", () => {
  it("skips digits in use and binds both keys", () => {
    expect(freeDigits(snapshot.tiling, [], "macos")[0]).toBe("2");
    const bound = bindDigit(null, "Mail", "3");
    expect(chordsFor(bound, { kind: "switch", workspace: "Mail" })).toEqual(["Alt+3"]);
    expect(chordsFor(bound, { kind: "send", workspace: "Mail" })).toEqual(["Alt+Shift+3"]);
    expect(freeDigits(bound, [], "macos")).not.toContain("3");
  });
});
