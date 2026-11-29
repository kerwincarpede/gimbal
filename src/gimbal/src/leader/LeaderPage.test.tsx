import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { emit } from "@tauri-apps/api/event";
import { describe, expect, it } from "vitest";
import type { RuntimeRequest } from "../runtime/api";
import type { ConfigSnapshot } from "../runtime/types";
import { mockCommands } from "../test/mockCommands";
import type { LeaderRequest } from "./api";
import LeaderPage from "./LeaderPage";
import type { LeaderStatus } from "./types";
import type { Profile } from "../workspace/api";

const snapshot = (extra: Partial<ConfigSnapshot> = {}): ConfigSnapshot => ({
  folder: "/config",
  revision: "r1",
  document: { version: 1, namespaces: {} },
  recoveredFrom: null,
  ...extra,
});

const defaultStatus = (extra: Partial<LeaderStatus> = {}): LeaderStatus => ({
  defaultTrigger: null,
  error: null,
  suggestions: ["Control+Alt+Space"],
  nativeInput: true,
  nativeError: null,
  portal: { state: "notUsed" },
  ...extra,
});

function backend({
  onRuntime = () => null,
  onLeader = () => null,
  first = snapshot(),
  status = defaultStatus(),
  profiles,
}: {
  onRuntime?: (request: RuntimeRequest) => unknown;
  onLeader?: (request: LeaderRequest) => unknown;
  first?: ConfigSnapshot;
  status?: LeaderStatus;
  /** Saved workspace profiles; without them, reading profiles fails. */
  profiles?: Profile[];
} = {}) {
  return mockCommands({
    ...(profiles && {
      workspace_request: ({ request }) => {
        if (request.kind !== "load") throw new Error(`Unexpected workspace request ${request.kind}`);
        return {
          folder: "/config",
          revision: first.revision,
          recoveredFrom: null,
          profileErrors: {},
          config: { profiles },
        };
      },
    }),
    runtime_request: ({ request }) => {
      const answer = onRuntime(request);
      if (answer !== null) return answer as never;
      if (request.kind === "load") return first;
      if (request.kind === "startAtLogin" || request.kind === "setStartAtLogin") return request.kind === "setStartAtLogin" && request.enabled;
      if (request.kind === "background") return { tray: false };
      if (request.kind === "revision") return first.revision;
      if (request.kind === "isTrusted") return false;
      if (request.kind === "setTrust") return request.trusted;
      return null;
    },
    leader_request: ({ request }) => {
      const answer = onLeader(request);
      if (answer !== null) return answer as never;
      if (request.kind === "status") return status;
      if (request.kind === "saveConfig") return { revision: "r2" };
      return null;
    },
  });
}

const kinds = (calls: ReturnType<typeof backend>) =>
  calls.map((c) => (c.payload as { request?: { kind: string } } | undefined)?.request?.kind);

describe("LeaderPage", () => {
  it("builds a menu and saves it through leader saveConfig against the loaded revision", async () => {
    const calls = backend();
    render(<LeaderPage />);
    fireEvent.click(await screen.findByRole("button", { name: "Add menu" }));
    fireEvent.click(screen.getByRole("button", { name: "Open" }));
    fireEvent.click(screen.getByRole("button", { name: "Add action" }));
    fireEvent.change(screen.getByLabelText("Label"), { target: { value: "Browser" } });
    expect(screen.getByRole("navigation", { name: "Breadcrumbs" })).toHaveTextContent("New menu");
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    expect(await screen.findByText("Saved.")).toBeInTheDocument();
    const save = calls.find((c) => kinds([c])[0] === "saveConfig");
    expect(save?.payload).toMatchObject({
      request: {
        kind: "saveConfig",
        basedOn: "r1",
        config: { items: [{ type: "submenu", items: [{ action: { label: "Browser" } }] }] },
      },
    });
  });

  it("records multiple triggers, adjusts hold threshold, assigns submenu targets and detects conflicts", async () => {
    const calls = backend();
    render(<LeaderPage />);
    fireEvent.click(await screen.findByRole("button", { name: "Add menu" }));
    fireEvent.change(screen.getByLabelText("Label"), { target: { value: "Work" } });

    // Pick a suggested shortcut for trigger 1.
    fireEvent.click(screen.getByRole("button", { name: "Control+Alt+Space" }));
    expect(screen.getByRole("button", { name: "Record again (Control+Alt+Space)" })).toBeInTheDocument();

    // Add trigger 2, switch to Hold, record Tab, adjust threshold and assign to Work submenu.
    fireEvent.click(screen.getByRole("button", { name: "Add trigger" }));
    const modes = screen.getAllByLabelText("Activation");
    fireEvent.change(modes[1], { target: { value: "hold" } });
    expect(screen.getByLabelText("Hold threshold (ms)")).toHaveValue(300);
    expect(screen.getByText(/short press sends the original key on release/)).toBeInTheDocument();

    const recordBtn = screen.getByRole("button", { name: "Record a key" });
    fireEvent.click(recordBtn);
    await waitFor(() => expect(calls).toContainEqual(expect.objectContaining({ payload: { request: { kind: "recordTrigger", enabled: true } } })));
    const activeBtn = await screen.findByRole("button", { name: /Press a key/ });
    // Reject unsupported key and MetaRight on non-macOS before accepting Tab.
    fireEvent.keyDown(activeBtn, { code: "KeyA" });
    expect(screen.getByText(/Use Tab, Space or F1 through F12/)).toHaveAttribute("role", "alert");
    fireEvent.keyDown(activeBtn, { code: "MetaRight", metaKey: true });
    expect(screen.getByText(/On macOS you can also use Right Command/)).toHaveAttribute("role", "alert");
    fireEvent.keyDown(activeBtn, { code: "Tab" });
    expect(screen.getByRole("button", { name: "Record again (Tab)" })).toBeInTheDocument();

    // Threshold out of range disables Save; valid value enables it.
    fireEvent.change(screen.getByLabelText("Hold threshold (ms)"), { target: { value: "0" } });
    expect(screen.getByRole("alert")).toHaveTextContent("Set the hold threshold between 1 ms and 5000 ms.");
    expect(screen.getByRole("button", { name: "Save" })).toBeDisabled();
    fireEvent.change(screen.getByLabelText("Hold threshold (ms)"), { target: { value: "450" } });

    const targets = screen.getAllByLabelText("Opens");
    fireEvent.change(targets[1], { target: { value: JSON.stringify(["a"]) } });
    expect(screen.getByRole("button", { name: "Save" })).toBeEnabled();

    // Deleting a submenu targeted by a trigger is blocked until reassigned.
    fireEvent.click(screen.getByRole("button", { name: "Delete" }));
    expect(screen.getByRole("alert")).toHaveTextContent(/Reassign the triggers/);

    // Renaming the submenu key remaps the trigger path automatically.
    fireEvent.keyDown(screen.getByLabelText("Key"), { key: "w" });
    expect(screen.getAllByLabelText("Opens")[1]).toHaveValue(JSON.stringify(["w"]));

    // Duplicate trigger key is flagged and disables Save.
    fireEvent.click(screen.getByRole("button", { name: "Add trigger" }));
    fireEvent.click(screen.getByRole("button", { name: "Record a key" }));
    const thirdBtn = await screen.findByRole("button", { name: /Press a key/ });
    fireEvent.keyDown(thirdBtn, { code: "Space", ctrlKey: true, altKey: true });
    expect(screen.getByRole("alert")).toHaveTextContent("Two triggers use Control+Alt+Space.");
    expect(screen.getByRole("button", { name: "Save" })).toBeDisabled();

    fireEvent.click(screen.getByRole("button", { name: "Remove trigger 3" }));
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    expect(await screen.findByText("Saved.")).toBeInTheDocument();
  });

  it("stops recording cleanly on Escape and allows Right Command on macOS", async () => {
    const macStatus = defaultStatus({
      defaultTrigger: { key: "MetaRight", mode: "tap", path: [], holdMs: 300 },
    });
    const calls = backend({ status: macStatus });
    render(<LeaderPage />);
    const btn = await screen.findByRole("button", { name: "Record again (Right Command)" });
    fireEvent.click(btn);
    const active = await screen.findByRole("button", { name: /Press a key/ });
    fireEvent.keyDown(active, { code: "Escape" });
    await waitFor(() =>
      expect(calls).toContainEqual(expect.objectContaining({ payload: { request: { kind: "recordTrigger", enabled: false } } })),
    );
    // Switch mode to shortcut clears MetaRight so user picks a shortcut key.
    fireEvent.change(screen.getByLabelText("Activation"), { target: { value: "shortcut" } });
    expect(screen.getByRole("button", { name: "Record a key" })).toBeInTheDocument();
  });

  it("shows platform availability and Wayland portal guidance when native capture is unavailable", async () => {
    backend({
      status: defaultStatus({
        nativeInput: false,
        nativeError: "Wayland does not allow Gimbal to capture key holds.",
        portal: { state: "unavailable", reason: "your desktop has no shortcuts portal" },
      }),
      first: snapshot({
        document: {
          version: 1,
          namespaces: {
            leader: {
              triggers: [{ key: "Tab", mode: "hold", path: [], holdMs: 300 }],
              items: [],
            },
          },
        },
      }),
    });
    render(<LeaderPage />);
    const section = await screen.findByRole("region", { name: "Leader triggers" });
    expect(section).toHaveTextContent("Wayland does not allow Gimbal to capture key holds.");
    expect(section).toHaveTextContent("Set a shortcut to open a menu.");
    expect(section).toHaveTextContent("gimbal --leader");
    expect(section).toHaveTextContent("Choose Shortcut to use this leader on this desktop.");
    expect(screen.getByRole("option", { name: "Tap" })).toBeDisabled();
    expect(screen.getByRole("option", { name: "Hold" })).toBeDisabled();
  });

  it("shows portal pending and bound messages and surfaces backend trigger errors", async () => {
    backend({
      status: defaultStatus({
        nativeInput: false,
        portal: { state: "pending" },
        error: "Could not register shortcut.",
      }),
    });
    render(<LeaderPage />);
    const section = await screen.findByRole("region", { name: "Leader triggers" });
    expect(section).toHaveTextContent("Approve the shortcuts in your desktop’s prompt.");
    expect(screen.getByRole("alert")).toHaveTextContent("Could not register shortcut.");
  });

  it("moves, reorders, duplicates and deletes items, and refuses duplicate keys", async () => {
    backend();
    render(<LeaderPage />);
    fireEvent.click(await screen.findByRole("button", { name: "Add menu" }));
    fireEvent.change(screen.getByLabelText("Label"), { target: { value: "Apps" } });
    fireEvent.click(screen.getByRole("button", { name: "Add action" }));
    fireEvent.change(screen.getByLabelText("Label"), { target: { value: "Notes" } });
    fireEvent.click(screen.getAllByRole("button", { name: "Duplicate" })[1]);
    fireEvent.click(screen.getByRole("button", { name: "Move c up" }));
    expect(screen.getAllByRole("listitem")[1]).toHaveTextContent("c");

    // Move duplicated action into the Apps submenu.
    fireEvent.change(screen.getByLabelText("Move to"), { target: { value: JSON.stringify(["a"]) } });
    fireEvent.click(screen.getByRole("button", { name: "Move" }));
    expect(screen.getByRole("navigation", { name: "Breadcrumbs" })).toHaveTextContent("Apps");
    expect(screen.getAllByRole("listitem")).toHaveLength(1);

    // Go back to root and verify duplicate key refusal.
    fireEvent.click(screen.getByRole("button", { name: "Root" }));
    fireEvent.click(screen.getByRole("button", { name: "Notes" }));
    fireEvent.keyDown(screen.getByLabelText("Key"), { key: "a" });
    expect(screen.getByRole("alert")).toHaveTextContent("Two items in one menu use a.");
    fireEvent.click(screen.getAllByRole("button", { name: "Delete" })[1]);
    expect(screen.getAllByRole("listitem")).toHaveLength(1);
  });

  it("offers Raycast deeplink setup and preserves encoded arguments around the shared target editor", async () => {
    backend();
    render(<LeaderPage />);
    fireEvent.click(await screen.findByRole("button", { name: "Add action" }));
    expect(screen.getByText(/unavailable on the selected platform/)).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Use Raycast deeplink" }));
    expect(screen.getByText(/Raycast handles its own confirmation/)).toBeInTheDocument();
    expect(screen.getByRole("alert")).toHaveTextContent("Paste the full Raycast deeplink.");
    expect(screen.getByRole("button", { name: "Save" })).toBeDisabled();
    fireEvent.change(screen.getByLabelText("URL"), {
      target: { value: "raycast://extensions/raycast/emoji-symbols/search?arguments=%7B%22query%22%3A%22hi%22%7D" },
    });
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Save" })).toBeEnabled();
  });

  it("previews navigation without running anything", async () => {
    const calls = backend();
    render(<LeaderPage />);
    fireEvent.click(await screen.findByRole("button", { name: "Add action" }));
    fireEvent.click(screen.getByRole("button", { name: "Preview" }));
    const preview = screen.getByRole("group", { name: "Preview" });
    fireEvent.keyDown(preview, { key: "a" });
    expect(screen.getByText(/Would run New action/)).toBeInTheDocument();
    fireEvent.keyDown(preview, { key: "Control" });
    expect(screen.queryByText("Nothing on Control.")).not.toBeInTheDocument();
    fireEvent.keyDown(preview, { key: "q" });
    expect(screen.getByText("Nothing on q.")).toBeInTheDocument();
    expect(kinds(calls)).not.toContain("run");
  });

  it("reports external editing conflicts on save, watch event and focus, and reloads", async () => {
    backend({
      onLeader: (request) => {
        if (request.kind === "saveConfig") throw new Error("The configuration changed outside Gimbal. Reload it before saving.");
        return null;
      },
    });
    render(<LeaderPage />);
    fireEvent.click(await screen.findByRole("button", { name: "Add action" }));
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    const reload = await screen.findByRole("button", { name: "Reload" });
    expect(screen.getByRole("button", { name: "Save" })).toBeDisabled();
    fireEvent.click(reload);
    await waitFor(() => expect(screen.queryByRole("button", { name: "Reload" })).not.toBeInTheDocument());

    await act(async () => {
      await emit("runtime://config-changed", { revision: "r99" });
    });
    expect(await screen.findByText(/changed outside Gimbal/)).toBeInTheDocument();
  });

  it("notices outside edits when the window regains focus", async () => {
    backend({ onRuntime: (request) => (request.kind === "revision" ? "r9" : null) });
    render(<LeaderPage />);
    await screen.findByRole("button", { name: "Add action" });
    await waitFor(() => {
      fireEvent.focus(window);
      expect(screen.getByText(/changed outside Gimbal/)).toBeInTheDocument();
    });
  });

  it("keeps each action's command environment and trust toggle across actions and platform tabs", async () => {
    const calls = backend();
    render(<LeaderPage />);
    const env = () => screen.getByLabelText("Environment, one NAME=value per line");
    fireEvent.click(await screen.findByRole("button", { name: "Add action" }));
    fireEvent.change(screen.getByLabelText("Type"), { target: { value: "command" } });
    fireEvent.change(screen.getByLabelText("Program"), { target: { value: "echo" } });
    fireEvent.change(env(), { target: { value: "FOO=1" } });
    const trustBox = screen.getByRole("checkbox", { name: "Trust this command" });
    expect(trustBox).not.toBeChecked();
    fireEvent.click(trustBox);
    await waitFor(() => expect(trustBox).toBeChecked());
    expect(calls).toContainEqual(
      expect.objectContaining({ payload: { request: expect.objectContaining({ kind: "setTrust", trusted: true }) } }),
    );

    fireEvent.click(screen.getByRole("tab", { name: "Linux" }));
    fireEvent.click(screen.getByRole("button", { name: "Add action" }));
    expect(screen.getByRole("tab", { name: "Linux" })).toHaveAttribute("aria-selected", "true");
    fireEvent.click(screen.getByRole("tab", { name: "macOS" }));
    fireEvent.click(screen.getAllByRole("button", { name: "New action" })[0]);
    expect(env()).toHaveValue("FOO=1");
  });

  it("says when the last good copy was opened", async () => {
    backend({ first: snapshot({ recoveredFrom: "bad JSON" }) });
    render(<LeaderPage />);
    expect(await screen.findByText(/last good copy was opened/)).toBeInTheDocument();
  });

  it("wires Settings folder, import, export, Start at login and Quit, and warns before replacing dirty edits", async () => {
    const imported = snapshot({ revision: "r5" });
    const calls = backend({
      onRuntime: (request) => {
        if (request.kind === "import") return imported;
        return null;
      },
    });
    render(<LeaderPage />);
    const box = await screen.findByRole("checkbox", { name: "Start at login" });
    expect(box).not.toBeChecked();
    expect(await screen.findByText(/Open Gimbal again/)).toBeInTheDocument();
    fireEvent.click(box);
    await waitFor(() => expect(box).toBeChecked());

    // Editing shows the dirty hint before import/folder replacement.
    fireEvent.click(screen.getByRole("button", { name: "Add action" }));
    expect(screen.getByText(/Save your edits before importing/)).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Choose folder…" }));
    fireEvent.click(screen.getByRole("button", { name: "Import…" }));
    fireEvent.click(screen.getByRole("button", { name: "Export…" }));
    fireEvent.click(screen.getByRole("button", { name: "Quit Gimbal" }));
    await waitFor(() => expect(kinds(calls)).toEqual(expect.arrayContaining(["chooseFolder", "import", "export", "quit"])));
    expect(await screen.findByText(/changed outside Gimbal/)).toBeInTheDocument();
  });

  const macLayout = {
    platform: "macos" as const,
    displays: ["d"],
    placements: [{ id: "p", itemId: "i", title: "", displayId: "d", rect: { x: 0, y: 0, width: 50, height: 50 } }],
  };

  it("adds a workspace action by picking a saved profile and saves only its ID", async () => {
    const calls = backend({
      profiles: [
        { id: "work", name: "Work", items: [] },
        { id: "home", name: "Home", items: [], layouts: [macLayout] },
      ],
    });
    render(<LeaderPage />);
    fireEvent.click(await screen.findByRole("button", { name: "Add workspace action" }));
    const picker = screen.getByLabelText("Workspace profile");
    await waitFor(() => expect(picker).toBeEnabled());
    expect(screen.getByRole("alert")).toHaveTextContent("New workspace action: choose a workspace profile.");
    expect(screen.getByRole("button", { name: "Save" })).toBeDisabled();
    fireEvent.change(picker, { target: { value: "home" } });
    // A label that named nothing yet follows the chosen profile.
    expect(screen.getByLabelText("Label")).toHaveValue("Home");
    fireEvent.change(screen.getByLabelText("When chosen"), { target: { value: "restore" } });
    expect(screen.getByText(/Nothing is launched/)).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    expect(await screen.findByText("Saved.")).toBeInTheDocument();
    const save = calls.find((c) => kinds([c])[0] === "saveConfig");
    expect(save?.payload).toMatchObject({
      request: { config: { items: [{ type: "workspace", key: "a", label: "Home", profileId: "home", mode: "restore" }] } },
    });
  });

  it("flags a workspace action whose profile was removed by an import until another is chosen", async () => {
    backend({
      profiles: [{ id: "work", name: "Work", items: [] }],
      first: snapshot({
        document: {
          version: 1,
          namespaces: {
            leader: {
              triggers: [],
              items: [{ type: "workspace", key: "w", label: "Old", profileId: "gone", mode: "activate" }],
            },
          },
        },
      }),
    });
    render(<LeaderPage />);
    expect(await screen.findByRole("alert")).toHaveTextContent("Old: its workspace profile was removed. Choose another profile.");
    fireEvent.click(screen.getByRole("button", { name: "Old" }));
    expect(screen.getByText(/removed or replaced by an import/)).toBeInTheDocument();
    expect(screen.getByLabelText("Workspace profile")).toHaveValue("");
    fireEvent.change(screen.getByLabelText("Workspace profile"), { target: { value: "work" } });
    // A label the user chose stays.
    expect(screen.getByLabelText("Label")).toHaveValue("Old");
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Save" })).toBeEnabled();
  });

  it("keeps workspace actions editable when profiles cannot be read", async () => {
    backend();
    render(<LeaderPage />);
    fireEvent.click(await screen.findByRole("button", { name: "Add workspace action" }));
    expect(screen.getByLabelText("Workspace profile")).toBeDisabled();
    expect(screen.getByText(/loading or could not be read/)).toBeInTheDocument();
  });

  it("flags a restore-only workspace action whose profile has no layout here or anywhere", async () => {
    backend({
      onRuntime: (request) => (request.kind === "platform" ? "linux" : null),
      profiles: [
        { id: "bare", name: "Bare", items: [] },
        { id: "mac", name: "Mac desk", items: [], layouts: [macLayout] },
      ],
    });
    render(<LeaderPage />);
    fireEvent.click(await screen.findByRole("button", { name: "Add workspace action" }));
    const picker = screen.getByLabelText("Workspace profile");
    await waitFor(() => expect(picker).toBeEnabled());
    fireEvent.change(screen.getByLabelText("When chosen"), { target: { value: "restore" } });
    expect(screen.getByRole("option", { name: "Bare (no layout)" })).toBeInTheDocument();
    fireEvent.change(picker, { target: { value: "bare" } });
    expect(screen.getByText(/Bare has no display layout, so there is nothing to restore/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Save" })).toBeDisabled();
    fireEvent.change(picker, { target: { value: "mac" } });
    await waitFor(() =>
      expect(screen.getByText(/Mac desk has no display layout for Linux, so restoring it on this computer is refused/)).toBeInTheDocument(),
    );
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Save" })).toBeEnabled();
  });
});
