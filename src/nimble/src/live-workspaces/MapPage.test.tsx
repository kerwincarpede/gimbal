import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it } from "vitest";
import { ToastProvider } from "../app/toasts";
import type { BarSettingsRequest } from "../bar/api";
import { mockCommands } from "../test/mockCommands";
import WorkspacesPage from "./WorkspacesPage";
import type { NamedWorkspace, WorkspaceEdit, WorkspaceSnapshot } from "./api";
import type { TilingSettings } from "./tiling";

const builtIn = { id: "B", name: "Built-in", primary: true, builtIn: true, workArea: { x: 0, y: 0, width: 1512, height: 945 } };
const dell = { id: "D", name: "DELL", primary: false, workArea: { x: 1512, y: 0, width: 1920, height: 1080 } };
const row = (name: string, display: string): NamedWorkspace =>
  ({ name, color: null, display, enter: [], leave: [], keys: [], benches: [], commands: [] });

function backend() {
  let value: WorkspaceSnapshot = {
    folder: "/n", revision: "r1", upgraded: false, upgradeError: null, problem: null, notice: null, benches: [], overlay: "",
    workspaces: [row("Code", ""), row("Mail", "H")], tiling: { displays: [{ id: "H", layout: "accordion" }] }, leaderKeys: [],
    status: { ownership: "manager", enabled: true, permission: true, displays: [builtIn, dell] },
  };
  let revision = 1;
  const edits: WorkspaceEdit[] = [];
  const saves: TilingSettings[] = [];
  const bars: BarSettingsRequest[] = [];
  let kept = ["H"];
  mockCommands({
    live_workspace_request: ({ request }) => {
      if (request.kind === "load") return value;
      if (request.kind === "status") return value.status;
      if (request.kind === "edit") {
        const { edit } = request;
        edits.push(edit);
        if (edit.kind === "display") {
          value = { ...value, workspaces: value.workspaces.map((entry) => entry.name === edit.name ? { ...entry, display: edit.display } : entry) };
        }
        value = { ...value, revision: `r${++revision}` };
        return value;
      }
      return value;
    },
    runtime_request: ({ request }) => {
      if (request.kind !== "saveNamespace") throw new Error(`Unexpected ${request.kind}`);
      saves.push(request.value as TilingSettings);
      value = { ...value, tiling: request.value as TilingSettings, revision: `r${++revision}` };
      return { revision: value.revision };
    },
    bar_settings: (request) => {
      bars.push(request);
      if (request.forget) kept = kept.filter((id) => id !== request.forget);
      return { enabled: true, menuBarAutoHide: false, displays: [], kept };
    },
  });
  return {
    edits, saves, bars,
    plug: (displays: WorkspaceSnapshot["status"]["displays"], keptNow: string[]) => {
      value = { ...value, status: { ...value.status, displays } };
      kept = keptNow;
    },
  };
}

function page() {
  return render(<ToastProvider><WorkspacesPage /></ToastProvider>);
}

describe("the Workspaces map", () => {
  beforeEach(() => {
    localStorage.clear();
    localStorage.setItem("nimble.workspaces.knownDisplays", JSON.stringify([{ id: "H", name: "HISENSE" }]));
  });

  it("moves a Workspace by dragging its chip to another display, with Undo", async () => {
    const { edits } = backend();
    page();
    const chip = await screen.findByRole("button", { name: "Code, Workspace 1" });
    const target = screen.getByRole("list", { name: "Workspaces on DELL" });
    fireEvent.dragStart(chip.closest("li")!, { dataTransfer: { setData: () => {}, effectAllowed: "" } });
    fireEvent.dragOver(target);
    fireEvent.drop(target);
    await waitFor(() => expect(edits).toContainEqual({ kind: "display", name: "Code", display: "DELL" }));
    expect(await screen.findByText(/Moved Code to DELL\./)).toBeVisible();
    await waitFor(() => expect(within(screen.getByRole("list", { name: "Workspaces on DELL" })).getByRole("button", { name: "Code, Workspace 1" })).toBeVisible());
    fireEvent.click(screen.getByRole("button", { name: "Undo" }));
    await waitFor(() => expect(edits).toContainEqual({ kind: "display", name: "Code", display: "" }));
    expect(screen.queryByText(/Moved Code to DELL\./)).toBeNull();
  });

  it("lists the bar settings of a display unplugged while the page is open", async () => {
    const hisense = { id: "H", name: "HISENSE", primary: false, workArea: { x: 3432, y: 0, width: 3840, height: 2160 } };
    const { plug } = backend();
    plug([builtIn, dell, hisense], []);
    page();
    expect(await screen.findByRole("list", { name: "Workspaces on HISENSE" })).toBeInTheDocument();
    plug([builtIn, dell], ["H"]);
    await act(async () => { window.dispatchEvent(new Event("focus")); });
    const away = await screen.findByRole("region", { name: "Not connected" });
    fireEvent.click(await within(away).findByRole("button", { name: /HISENSE/ }));
    expect(await screen.findByText("Its bar layout and readings")).toBeVisible();
  });

  it("draws each display's name and size and its Workspaces under the screen, and the bar's numbers and readings", async () => {
    backend();
    page();
    const shelf = await screen.findByRole("list", { name: "Workspaces on Built-in" });
    expect(shelf.previousElementSibling).toHaveTextContent("Built-in");
    expect(shelf.previousElementSibling).toHaveTextContent("1512 × 945");
    expect(shelf.previousElementSibling?.previousElementSibling).toHaveClass("map-base");
    expect(shelf.previousElementSibling?.previousElementSibling?.previousElementSibling).toHaveClass("map-frame");
    expect(screen.getByRole("button", { name: "Workspace numbers on Built-in" })).toHaveTextContent("1");
    expect(screen.getByRole("button", { name: "Battery on Built-in" })).toHaveTextContent("100%");
    expect(screen.getByRole("button", { name: "Clock on Built-in" })).toHaveTextContent(/^\d\d:\d\d$/);
  });

  it("forgets a display that isn't connected: its layout, bar settings and Workspaces", async () => {
    const { edits, saves, bars } = backend();
    page();
    const away = await screen.findByRole("region", { name: "Not connected" });
    fireEvent.click(await within(away).findByRole("button", { name: /HISENSE/ }));
    expect(screen.getByText("Its bar layout and readings")).toBeVisible();
    fireEvent.click(screen.getByRole("button", { name: "Forget…" }));
    fireEvent.click(within(screen.getByRole("dialog", { name: "Forget HISENSE?" })).getByRole("button", { name: "Forget" }));
    await waitFor(() => expect(edits).toContainEqual({ kind: "display", name: "Mail", display: "" }));
    await waitFor(() => expect(saves[saves.length - 1]).toEqual({}));
    expect(bars).toContainEqual({ forget: "H" });
    expect(await screen.findByText("Forgot HISENSE")).toBeVisible();
    expect(screen.queryByRole("region", { name: "Not connected" })).toBeNull();
  });
});
