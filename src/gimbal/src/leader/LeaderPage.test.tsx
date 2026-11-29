import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import type { RuntimeRequest } from "../runtime/api";
import type { ConfigSnapshot } from "../runtime/types";
import { mockCommands } from "../test/mockCommands";
import LeaderPage from "./LeaderPage";

const snapshot = (extra: Partial<ConfigSnapshot> = {}): ConfigSnapshot => ({
  folder: "/config",
  revision: "r1",
  document: { version: 1, namespaces: {} },
  recoveredFrom: null,
  ...extra,
});

function backend(onRuntime: (request: RuntimeRequest) => unknown = () => null, first = snapshot()) {
  return mockCommands({
    runtime_request: ({ request }) => {
      const answer = onRuntime(request);
      if (answer !== null) return answer as never;
      if (request.kind === "load") return first;
      if (request.kind === "startAtLogin" || request.kind === "setStartAtLogin") return request.kind === "setStartAtLogin" && request.enabled;
      if (request.kind === "background") return { tray: false };
      if (request.kind === "saveNamespace") return { revision: "r2" };
      if (request.kind === "revision") return "r1";
      return null;
    },
    leader_request: ({ request }) =>
      request.kind === "status" ? { shortcut: null, error: null, suggestions: ["Control+Alt+Space"], nativeInput: false, portal: { state: "notUsed" } } : null,
  });
}

const kinds = (calls: ReturnType<typeof backend>) =>
  calls.map((c) => (c.payload as { request?: { kind: string } } | undefined)?.request?.kind);

describe("LeaderPage", () => {
  it("builds a menu and saves it against the loaded revision", async () => {
    const calls = backend();
    render(<LeaderPage />);
    fireEvent.click(await screen.findByRole("button", { name: "Add menu" }));
    fireEvent.click(screen.getByRole("button", { name: "Open" }));
    fireEvent.click(screen.getByRole("button", { name: "Add action" }));
    fireEvent.change(screen.getByLabelText("Label"), { target: { value: "Browser" } });
    expect(screen.getByRole("navigation", { name: "Breadcrumbs" })).toHaveTextContent("New menu");
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    expect(await screen.findByText("Saved.")).toBeInTheDocument();
    const save = calls.find((c) => kinds([c])[0] === "saveNamespace");
    expect(save?.payload).toMatchObject({
      request: { namespace: "leader", basedOn: "r1", value: { items: [{ type: "submenu", items: [{ action: { label: "Browser" } }] }] } },
    });
  });

  it("reorders, duplicates and deletes items, and refuses duplicate keys", async () => {
    backend();
    render(<LeaderPage />);
    fireEvent.click(await screen.findByRole("button", { name: "Add action" }));
    fireEvent.click(screen.getByRole("button", { name: "Duplicate" }));
    fireEvent.click(screen.getByRole("button", { name: "Move b up" }));
    expect(screen.getAllByRole("listitem")[0]).toHaveTextContent("b");
    fireEvent.keyDown(screen.getByLabelText("Key"), { key: "a" });
    expect(screen.getByRole("alert")).toHaveTextContent("Two items in one menu use a.");
    expect(screen.getByRole("button", { name: "Save" })).toBeDisabled();
    fireEvent.click(screen.getAllByRole("button", { name: "Delete" })[0]);
    expect(screen.getAllByRole("listitem")).toHaveLength(1);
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

  it("reports a conflict and reloads", async () => {
    backend((request) => {
      if (request.kind === "saveNamespace") throw new Error("The configuration changed outside Gimbal. Reload it before saving.");
      return null;
    });
    render(<LeaderPage />);
    fireEvent.click(await screen.findByRole("button", { name: "Add action" }));
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    const reload = await screen.findByRole("button", { name: "Reload" });
    fireEvent.click(reload);
    await waitFor(() => expect(screen.queryByRole("button", { name: "Reload" })).not.toBeInTheDocument());
  });

  it("notices outside edits when the window regains focus", async () => {
    backend((request) => (request.kind === "revision" ? "r9" : null));
    render(<LeaderPage />);
    await screen.findByRole("button", { name: "Add action" });
    // Fired until the listener, attached after the load, has seen it.
    await waitFor(() => {
      fireEvent.focus(window);
      expect(screen.getByText(/changed outside Gimbal/)).toBeInTheDocument();
    });
  });

  it("keeps each action's command environment when switching between actions", async () => {
    backend();
    render(<LeaderPage />);
    const env = () => screen.getByLabelText("Environment, one NAME=value per line");
    fireEvent.click(await screen.findByRole("button", { name: "Add action" }));
    fireEvent.change(screen.getByLabelText("Type"), { target: { value: "command" } });
    fireEvent.change(env(), { target: { value: "FOO=1" } });
    fireEvent.click(screen.getByRole("button", { name: "Add action" }));
    fireEvent.change(screen.getByLabelText("Type"), { target: { value: "command" } });
    expect(env()).toHaveValue("");
    fireEvent.click(screen.getAllByRole("button", { name: "New action" })[0]);
    expect(env()).toHaveValue("FOO=1");
  });

  it("keeps Save disabled while a target is invalid", async () => {
    backend();
    render(<LeaderPage />);
    fireEvent.click(await screen.findByRole("button", { name: "Add action" }));
    fireEvent.change(screen.getByLabelText("Type"), { target: { value: "url" } });
    expect(screen.getByRole("alert")).toHaveTextContent("New action on macOS: Enter a full URL");
    expect(screen.getByRole("button", { name: "Save" })).toBeDisabled();
  });

  it("saves only the shortcut, leaving unsaved menu edits unsaved", async () => {
    const calls = backend();
    render(<LeaderPage />);
    fireEvent.click(await screen.findByRole("button", { name: "Add action" }));
    fireEvent.click(screen.getByRole("button", { name: "Control+Alt+Space" }));
    await screen.findByText(/Press Control\+Alt\+Space anywhere/);
    await waitFor(() => expect(kinds(calls)).toContain("saveNamespace"));
    const save = calls.find((c) => kinds([c])[0] === "saveNamespace");
    expect(save?.payload).toMatchObject({ request: { value: { rootShortcut: "Control+Alt+Space", items: [] } } });
    expect(screen.getByRole("button", { name: "Save" })).toBeEnabled();
  });

  it("marks the shortcut in use", async () => {
    backend();
    render(<LeaderPage />);
    const button = await screen.findByRole("button", { name: "Control+Alt+Space" });
    expect(button).toHaveAttribute("aria-pressed", "false");
    fireEvent.click(button);
    await waitFor(() => expect(button).toHaveAttribute("aria-pressed", "true"));
  });

  it("says plainly when the desktop refused the shortcut, without also saying it works", async () => {
    mockCommands({
      runtime_request: ({ request }) => {
        if (request.kind === "load")
          return snapshot({ document: { version: 1, namespaces: { leader: { rootShortcut: "Control+Alt+Space", items: [] } } } }) as never;
        if (request.kind === "background") return { tray: true } as never;
        return false as never;
      },
      leader_request: () => ({
        shortcut: "Control+Alt+Space",
        error: null,
        suggestions: ["Control+Alt+Space"],
        nativeInput: false,
        portal: { state: "unavailable", reason: "your desktop has no shortcuts portal" },
      }),
    });
    render(<LeaderPage />);
    const section = await screen.findByRole("region", { name: "Leader shortcut" });
    await waitFor(() => expect(section).toHaveTextContent("Your desktop did not accept Control+Alt+Space: your desktop has no shortcuts portal."));
    expect(section).not.toHaveTextContent(/anywhere/);
    expect(section).toHaveTextContent("runs gimbal --leader");
    expect(section.textContent).not.toContain("`");
  });

  it("keeps the platform tab when another action is picked", async () => {
    backend();
    render(<LeaderPage />);
    fireEvent.click(await screen.findByRole("button", { name: "Add action" }));
    fireEvent.click(screen.getByRole("tab", { name: "Linux" }));
    fireEvent.click(screen.getByRole("button", { name: "Add action" }));
    expect(screen.getByRole("tab", { name: "Linux" })).toHaveAttribute("aria-selected", "true");
    fireEvent.click(screen.getAllByRole("button", { name: "New action" })[0]);
    expect(screen.getByRole("tab", { name: "Linux" })).toHaveAttribute("aria-selected", "true");
  });

  it("says when the last good copy was opened", async () => {
    backend(() => null, snapshot({ recoveredFrom: "bad JSON" }));
    render(<LeaderPage />);
    expect(await screen.findByText(/last good copy was opened/)).toBeInTheDocument();
  });

  it("chooses a root shortcut only when asked", async () => {
    const calls = backend();
    render(<LeaderPage />);
    expect(await screen.findByText(/Gimbal uses none until you choose/)).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Control+Alt+Space" }));
    expect(await screen.findByText(/Press Control\+Alt\+Space anywhere/)).toBeInTheDocument();
    expect(kinds(calls)).toContain("setShortcut");
    expect(kinds(calls)).toContain("saveNamespace");
  });

  it("keeps Start at login off until it is turned on, and explains reopening without a tray", async () => {
    const calls = backend();
    render(<LeaderPage />);
    const box = await screen.findByRole("checkbox", { name: "Start at login" });
    expect(box).not.toBeChecked();
    expect(await screen.findByText(/Open Gimbal again/)).toBeInTheDocument();
    fireEvent.click(box);
    await waitFor(() => expect(box).toBeChecked());
    expect(calls).toContainEqual(expect.objectContaining({ payload: { request: { kind: "setStartAtLogin", enabled: true } } }));
    fireEvent.click(screen.getByRole("button", { name: "Choose folder…" }));
    fireEvent.click(screen.getByRole("button", { name: "Import…" }));
    fireEvent.click(screen.getByRole("button", { name: "Export…" }));
    fireEvent.click(screen.getByRole("button", { name: "Quit Gimbal" }));
    await waitFor(() => expect(kinds(calls)).toEqual(expect.arrayContaining(["chooseFolder", "import", "export"])));
    await waitFor(() => expect(kinds(calls)).toContain("quit"));
  });
});
