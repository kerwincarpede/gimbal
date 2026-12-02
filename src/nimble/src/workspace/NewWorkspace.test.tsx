import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { HostContext } from "../app/platform";
import type { Action } from "../runtime/types";
import { mockCommands } from "../test/mockCommands";
import type { Displays, OpenWindows, Profile, WorkspaceDisplay } from "./api";
import NewWorkspace, { type Start } from "./NewWorkspace";

const OFF = { type: "unavailable" } as const;
const FIGMA = { kind: "bundleId", id: "com.figma.Desktop" } as const;
const SLACK = { kind: "bundleId", id: "com.tinyspeck.slackmacgap" } as const;
const builtIn: WorkspaceDisplay = { id: "d1", name: "Built-in", workArea: { x: 0, y: 0, width: 1512, height: 944 }, primary: true };
const displays: Displays = { platform: "macos", displays: [builtIn], wayland: false, unavailable: null };

const notes: Action = { id: "notes", label: "Notes", targets: { macos: { type: "folder", path: "~/Notes" }, windows: OFF, linux: OFF } };
const existing: Profile[] = [{ id: "work", name: "Client work", items: [notes], color: 1 }];

const windowsOpen: OpenWindows = {
  available: true,
  reason: null,
  displays: [builtIn],
  windows: [
    { id: "w1", app: FIGMA, appName: "Figma", title: "Homepage", displayId: "d1", rect: { x: 0, y: 0, width: 50, height: 100 } },
    { id: "w2", app: FIGMA, appName: "Figma", title: "Icons", displayId: "d1", rect: { x: 50, y: 0, width: 50, height: 100 } },
    { id: "w3", app: SLACK, appName: "Slack", title: "", displayId: "d9", rect: { x: 0, y: 0, width: 100, height: 100 } },
  ],
};

/** A backend whose open windows come from `open`; it throws when `open` does. */
function backend(open: () => OpenWindows = () => windowsOpen) {
  return mockCommands({
    workspace_request: ({ request }) => {
      if (request.kind === "openWindows") return open();
      if (request.kind === "checkApps") return request.apps.map(() => true);
      if (request.kind === "apps") return [];
      throw new Error(`Unexpected ${request.kind}`);
    },
    runtime_request: ({ request }) => {
      throw new Error(`Unexpected ${request.kind}`);
    },
  });
}

function show(start: Start | undefined, profiles: Profile[] = existing) {
  const onCreate = vi.fn<(profile: Profile) => void>();
  const onClose = vi.fn();
  render(
    <HostContext.Provider value={{ platform: "macos", wayland: false }}>
      <NewWorkspace profiles={profiles} displays={displays} start={start} onCreate={onCreate} onClose={onClose} />
    </HostContext.Provider>,
  );
  return { onCreate, onClose };
}

const footer = () => screen.getByRole("dialog").querySelector(".dlg-foot [role=status]") as HTMLElement;
const create = () => screen.getByRole("button", { name: "Create bench" });
const tab = (name: RegExp) => within(screen.getByRole("navigation", { name: "Steps" })).getByRole("button", { name });

describe("NewWorkspace", () => {
  it("offers both starts and counts what is open now", async () => {
    backend();
    const { onClose } = show(undefined);
    expect(screen.getByRole("dialog", { name: "How do you want to start?" })).toBeInTheDocument();
    expect(screen.getByText("Looking…")).toBeInTheDocument();
    expect(await screen.findByText("3 windows open")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(onClose).toHaveBeenCalled();

    fireEvent.click(screen.getByRole("button", { name: /Blank/ }));
    expect(screen.getByRole("dialog", { name: "Untitled bench" })).toBeInTheDocument();
    // Back from the first step returns to the start screen.
    fireEvent.click(screen.getByRole("button", { name: "Back" }));
    expect(await screen.findByRole("dialog", { name: "How do you want to start?" })).toBeInTheDocument();
    await act(async () => {});
  });

  it("walks a blank bench through Name, What opens and Arrange windows", async () => {
    vi.spyOn(crypto, "randomUUID").mockReturnValue("1-2-3-4-5");
    backend();
    const { onCreate } = show("blank");
    const name = screen.getByLabelText("Name");
    // A blank start has no start screen to go back to.
    expect(screen.queryByRole("button", { name: "Back" })).not.toBeInTheDocument();
    expect(create()).toBeDisabled();
    expect(create()).toHaveAttribute("title", "Name this bench to create it.");
    expect(footer()).toHaveTextContent("Name this bench to create it.");
    expect(tab(/Name/)).toHaveTextContent("Needs a name");
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();

    fireEvent.change(name, { target: { value: " client WORK " } });
    expect(screen.getByRole("alert")).toHaveTextContent("Another bench is already called “client WORK”.");
    expect(name).toHaveAttribute("aria-invalid", "true");
    expect(tab(/Name/)).toHaveTextContent("Name already used");

    fireEvent.change(name, { target: { value: "" } });
    expect(screen.getByRole("alert")).toHaveTextContent("Name this bench to create it.");

    fireEvent.change(name, { target: { value: " Writing " } });
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(screen.getByRole("dialog", { name: "Writing" })).toBeInTheDocument();
    expect(tab(/Name/)).toHaveTextContent("Writing");
    expect(footer()).toHaveTextContent("Add something to open first.");

    // The first free colour is picked, and a ring is the default mark.
    const colours = screen.getByRole("radiogroup", { name: "Colour" });
    expect(within(colours).getByRole("radio", { name: "Teal" })).toHaveAttribute("aria-checked", "true");
    fireEvent.click(within(colours).getByRole("radio", { name: "Ochre" }));
    expect(within(colours).getByRole("radio", { name: "Ochre" })).toHaveAttribute("aria-checked", "true");
    const marks = screen.getByRole("radiogroup", { name: "Mark" });
    expect(within(marks).getByRole("radio", { name: "Ring" })).toHaveAttribute("aria-checked", "true");
    fireEvent.click(within(marks).getByRole("radio", { name: "Diamond" }));
    expect(within(marks).getByRole("radio", { name: "Diamond" })).toHaveAttribute("aria-checked", "true");

    // Enter moves on to What opens.
    fireEvent.keyDown(name, { key: "Enter" });
    expect(screen.getByRole("heading", { name: "What should open?" })).toBeInTheDocument();
    expect(tab(/What opens/)).toHaveTextContent("Nothing yet");
    expect(screen.getByText(/Nothing here yet/)).toBeInTheDocument();

    const website = screen.getByRole("button", { name: /Website/ });
    fireEvent.click(website);
    expect(website).toHaveAttribute("aria-pressed", "true");
    fireEvent.click(website);
    expect(website).toHaveAttribute("aria-pressed", "false");
    fireEvent.click(website);
    fireEvent.change(screen.getByLabelText("Address"), { target: { value: "https://linear.app/acme" } });
    fireEvent.click(screen.getByRole("button", { name: "Add website" }));
    expect(screen.queryByLabelText("Address")).not.toBeInTheDocument();
    const list = screen.getByRole("list", { name: "Things to open" });
    expect(within(list).getByText("linear.app")).toBeInTheDocument();
    expect(tab(/What opens/)).toHaveTextContent("1 thing");
    expect(footer()).toHaveTextContent("Ready to create");
    expect(create()).toBeEnabled();

    // Removing the only thing blocks creating again.
    fireEvent.click(screen.getByRole("button", { name: "Remove linear.app" }));
    expect(footer()).toHaveTextContent("Add something to open first.");
    fireEvent.click(screen.getByRole("button", { name: /Folder/ }));
    fireEvent.change(screen.getByLabelText("Folder"), { target: { value: "~/Writing" } });
    fireEvent.click(screen.getByRole("button", { name: "Add folder" }));
    // Closing the adder without adding keeps the list.
    fireEvent.click(screen.getByRole("button", { name: /Command/ }));
    fireEvent.click(within(screen.getByText("Add a command").closest(".adder") as HTMLElement).getByRole("button", { name: "Close" }));
    expect(screen.queryByText("Add a command")).not.toBeInTheDocument();
    expect(within(screen.getByRole("list", { name: "Things to open" })).getByText("Writing")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /Next/ }));
    expect(screen.getByRole("heading", { name: "Arrange windows" })).toBeInTheDocument();
    expect(tab(/Arrange windows/)).toHaveTextContent("Optional");
    expect(screen.queryByRole("button", { name: /Next/ })).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Use connected displays" }));
    expect(tab(/Arrange windows/)).toHaveTextContent("1 setup · 0 windows");

    fireEvent.click(screen.getByRole("button", { name: "Back" }));
    expect(screen.getByRole("heading", { name: "What should open?" })).toBeInTheDocument();
    fireEvent.click(tab(/Name/));
    expect(tab(/Name/)).toHaveAttribute("aria-current", "step");
    expect(screen.getByLabelText("Name")).toHaveValue(" Writing ");

    fireEvent.click(create());
    expect(onCreate).toHaveBeenCalledWith(
      expect.objectContaining({
        name: "Writing",
        color: 4,
        glyph: "diamond",
        items: [expect.objectContaining({ label: "Writing", targets: expect.objectContaining({ macos: { type: "folder", path: "~/Writing" } }) })],
        layouts: [expect.objectContaining({ platform: "macos", displays: ["d1"] })],
      }),
    );
    await act(async () => {});
  });

  it("falls back to Moss when every colour is taken", () => {
    backend();
    const taken = [1, 2, 3, 4, 5, 6].map((color) => ({ id: `p${color}`, name: `P${color}`, items: [], color }));
    show("blank", taken);
    expect(screen.getByRole("radio", { name: "Moss" })).toHaveAttribute("aria-checked", "true");
  });

  it("keeps the ticked windows from what's open now", async () => {
    let n = 0;
    vi.spyOn(crypto, "randomUUID").mockImplementation(() => `0-0-0-0-${(n += 1)}`);
    const calls = backend();
    const { onCreate } = show("capture");
    expect(screen.getByRole("dialog", { name: "Keep what you have open" })).toBeInTheDocument();
    expect(screen.getByText(/Looking at what's open/)).toBeInTheDocument();
    const list = await screen.findByRole("list", { name: "Open now" });
    expect(calls.map((call) => call.payload)).toContainEqual({ request: { kind: "openWindows" } });
    const boxes = within(list).getAllByRole("checkbox");
    expect(boxes).toHaveLength(3);
    for (const box of boxes) {
      expect(box).toHaveAttribute("aria-checked", "false");
      fireEvent.click(box);
    }
    expect(screen.getByLabelText("Capture workspace and order")).not.toBeChecked();
    expect(boxes[0]).toHaveTextContent("Homepage · Built-in");
    // A window on a display that is not connected shows no display name.
    expect(boxes[2]).not.toHaveTextContent("·");
    // Two Figma windows are one thing.
    expect(screen.getByRole("button", { name: "Continue with 2 things" })).toBeEnabled();

    fireEvent.click(boxes[2]);
    expect(boxes[2]).toHaveAttribute("aria-checked", "false");
    expect(screen.getByRole("button", { name: "Continue with 1 thing" })).toBeEnabled();
    fireEvent.click(boxes[0]);
    fireEvent.click(boxes[1]);
    expect(screen.getByRole("button", { name: "Continue with 0 things" })).toBeDisabled();
    fireEvent.click(boxes[1]);
    fireEvent.click(boxes[2]);

    fireEvent.click(screen.getByRole("button", { name: "Continue with 2 things" }));
    expect(screen.getByRole("dialog", { name: "Untitled bench" })).toBeInTheDocument();
    expect(tab(/What opens/)).toHaveTextContent("2 things");
    expect(tab(/Arrange windows/)).toHaveTextContent("1 setup · 2 windows");

    // Back from Name returns to the windows, still ticked as they were.
    fireEvent.click(screen.getByRole("button", { name: "Back" }));
    const again = await screen.findByRole("list", { name: "Open now" });
    expect(within(again).getAllByRole("checkbox").map((box) => box.getAttribute("aria-checked"))).toEqual(["false", "true", "true"]);
    fireEvent.click(screen.getByRole("button", { name: "Continue with 2 things" }));

    fireEvent.change(screen.getByLabelText("Name"), { target: { value: "Design" } });
    fireEvent.click(tab(/What opens/));
    const items = screen.getByRole("list", { name: "Things to open" });
    expect(within(items).getByText("Figma")).toBeInTheDocument();
    expect(within(items).getByText("Slack")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Remove Slack" }));
    fireEvent.click(create());
    const made = onCreate.mock.lastCall?.[0];
    expect(made?.name).toBe("Design");
    expect(made?.items.map((item) => item.label)).toEqual(["Figma"]);
    expect(made?.layouts?.[0].placements).toEqual([expect.objectContaining({ title: "Icons", displayId: "d1", rect: { x: 50, y: 0, width: 50, height: 100 } })]);

    // Back from capture goes to the start screen.
    await act(async () => {});
  });

  it("captures workspace and order only for ticked rows when opted in", async () => {
    backend(() => ({ ...windowsOpen, windows: windowsOpen.windows.map((window, index) => ({ ...window, assignment: { state: "managed", desk: "Code", order: 2 - index } })) }));
    const { onCreate } = show("capture");
    const rows = within(await screen.findByRole("list", { name: "Open now" })).getAllByRole("checkbox");
    fireEvent.click(rows[0]);
    fireEvent.click(rows[1]);
    fireEvent.click(screen.getByLabelText("Capture workspace and order"));
    fireEvent.click(screen.getByRole("button", { name: "Continue with 1 thing" }));
    fireEvent.change(screen.getByLabelText("Name"), { target: { value: "Coding" } });
    fireEvent.click(create());
    expect(onCreate.mock.lastCall?.[0].layouts?.[0].placements.map((p) => [p.title, p.desk])).toEqual([["Icons", "Code"], ["Homepage", "Code"]]);
  });

  it("goes from the capture screen back to the start screen", async () => {
    backend();
    show(undefined);
    fireEvent.click(await screen.findByRole("button", { name: /From what's open now/ }));
    await screen.findByRole("list", { name: "Open now" });
    fireEvent.click(screen.getByRole("button", { name: "Back" }));
    expect(screen.getByRole("dialog", { name: "How do you want to start?" })).toBeInTheDocument();
    await act(async () => {});
  });

  it("says when there are no windows open", async () => {
    backend(() => ({ ...windowsOpen, windows: [] }));
    show("capture");
    expect(await screen.findByText("No windows are open.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Continue with 0 things" })).toBeDisabled();
  });

  it("explains why capture is unavailable and offers to start blank", async () => {
    backend(() => ({ available: false, reason: "Wayland doesn't share window positions.", displays: [], windows: [] }));
    show(undefined);
    expect(await screen.findByText("Not available here")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: /From what's open now/ }));
    expect(await screen.findByText(/Wayland doesn't share window positions\./)).toBeInTheDocument();
    expect(screen.queryByRole("list", { name: "Open now" })).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Start blank" }));
    expect(screen.getByRole("dialog", { name: "Untitled bench" })).toBeInTheDocument();
    // With nothing captured, Back goes to the start screen.
    fireEvent.click(screen.getByRole("button", { name: "Back" }));
    expect(screen.getByRole("dialog", { name: "How do you want to start?" })).toBeInTheDocument();
    await act(async () => {});
  });

  it("shows a failed or unexplained capture", async () => {
    backend(() => {
      throw new Error("No window list");
    });
    show("capture");
    expect(await screen.findByText(/No window list/)).toBeInTheDocument();
  });

  it("uses a general reason when the backend gives none", async () => {
    backend(() => ({ available: false, reason: null, displays: [], windows: [] }));
    show("capture");
    await waitFor(() => expect(screen.getByText(/Nimble can't see the open windows here\./)).toBeInTheDocument());
  });
});
