import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { resetSettings } from "../runtime/settingStore";
import { beforeEach, describe, expect, it } from "vitest";
import { ToastProvider } from "../app/toasts";
import { mockCommands } from "../test/mockCommands";
import type { LeaderRequest } from "./api";
import SaveBar from "./SaveBar";
import SaveStatus from "./SaveStatus";
import type { Leader, LeaderStatus, LoadedConfig } from "./types";
import { LeadersContext, useLeaderStore, useLeaders } from "./useLeaders";

const STATUS: LeaderStatus = { error: null, suggestions: [], nativeInput: true, portal: { state: "notUsed" } };

function leader(name: string): Leader {
  return { id: "main", name, trigger: { key: "MetaRight", mode: "tap", holdMs: 300 }, helpMode: "delayed", helpDelayMs: 2000, items: [] };
}

const loaded = (name: string, revision: string): LoadedConfig => ({ config: { leaders: [leader(name)] }, revision, recoveredFrom: null });

/** Renames the first leader, as Leader Cuts would. */
function Rename() {
  const { config, edit } = useLeaders();
  const first = config?.leaders[0];
  return (
    <input
      aria-label="Leader name"
      value={first?.name ?? ""}
      onChange={(event) => config && edit({ leaders: config.leaders.map((l, i) => (i === 0 ? { ...l, name: event.target.value } : l)) })}
    />
  );
}

function Window() {
  const store = useLeaderStore();
  return (
    <ToastProvider>
      <LeadersContext.Provider value={store}>
        <Rename />
        <SaveStatus />
        <SaveBar />
      </LeadersContext.Provider>
    </ToastProvider>
  );
}

type Save = (request: Extract<LeaderRequest, { kind: "saveConfig" }>) => { revision: string } | Promise<{ revision: string }>;

function start(save: Save, loads: LoadedConfig[] = [loaded("Main", "rev-1")]) {
  let loadCount = 0;
  const calls = mockCommands({
    leader_request: ({ request }) => {
      if (request.kind === "status") return STATUS;
      if (request.kind === "load") return loads[Math.min(loadCount++, loads.length - 1)];
      if (request.kind === "saveConfig") return save(request);
      throw new Error(`Unexpected ${request.kind}`);
    },
  });
  render(<Window />);
  const requests = () => calls.filter(({ cmd }) => cmd === "leader_request").map(({ payload }) => (payload as { request: LeaderRequest }).request);
  return { requests };
}

/** The bar, while it shows; hidden from assistive technology otherwise. */
const bar = () => screen.queryByRole("region", { name: "Unsaved changes" });

async function rename(name: string) {
  const input = await screen.findByDisplayValue("Main");
  fireEvent.change(input, { target: { value: name } });
}


describe("SaveBar with autosave off", () => {
  beforeEach(() => resetSettings({ autosave: false }));

  it("stays hidden until an edit, then saves it against the loaded revision", async () => {
    const { requests } = start(() => ({ revision: "rev-2" }));
    await screen.findByDisplayValue("Main");
    expect(bar()).not.toBeInTheDocument();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();

    await rename("Code");
    expect(bar()).toBeInTheDocument();
    expect(screen.getByText("Unsaved changes to Leader Cuts")).toBeInTheDocument();
    expect(screen.getByText("Your Leader Cuts changes are not saved yet.")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    expect(await screen.findByText("Leader Cuts saved")).toBeInTheDocument();
    expect(requests()).toContainEqual({ kind: "saveConfig", config: { leaders: [leader("Code")] }, basedOn: "rev-1" });
    expect(bar()).not.toBeInTheDocument();
  });

  it("says what blocks saving, and Discard goes back to what is saved", async () => {
    start(() => ({ revision: "rev-2" }));
    await rename("");
    expect(screen.getByRole("alert")).toHaveTextContent("Name each leader.");
    expect(screen.getByRole("button", { name: "Save" })).toBeDisabled();

    fireEvent.click(screen.getByRole("button", { name: "Discard" }));
    expect(screen.getByLabelText("Leader name")).toHaveValue("Main");
    expect(bar()).not.toBeInTheDocument();
  });

  it("shows Saving… while the save runs", async () => {
    let finish: (value: { revision: string }) => void = () => {};
    start(() => new Promise((resolve) => (finish = resolve)));
    await rename("Code");
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    expect(await screen.findByRole("button", { name: "Saving…" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Discard" })).toBeDisabled();
    await act(async () => finish({ revision: "rev-2" }));
    expect(bar()).not.toBeInTheDocument();
  });

  it("shows a failed save's reason and keeps the edits", async () => {
    start(() => {
      throw new Error("The disk is full.");
    });
    await rename("Code");
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("The disk is full.");
    expect(screen.getByRole("button", { name: "Save" })).toBeEnabled();
    expect(screen.queryByText("Leader Cuts saved")).not.toBeInTheDocument();
  });

  it("offers Reload after the file changed outside Nimble", async () => {
    const { requests } = start(() => {
      throw new Error("The configuration changed outside Nimble.");
    }, [loaded("Main", "rev-1"), loaded("Outside", "rev-5")]);
    await rename("Code");
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("The configuration changed outside Nimble. Reload to get the latest");
    expect(screen.queryByRole("button", { name: "Save" })).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Reload" }));
    expect(await screen.findByDisplayValue("Outside")).toBeInTheDocument();
    await waitFor(() => expect(bar()).not.toBeInTheDocument());
    expect(requests().filter(({ kind }) => kind === "load")).toHaveLength(2);
  });
});

describe("SaveBar with autosave on", () => {
  beforeEach(() => resetSettings());

  const saves = (requests: () => LeaderRequest[]) => requests().filter(({ kind }) => kind === "saveConfig");
  /** The autosave warning, when something blocks saving; hidden when clean or saving normally. */
  const saveState = () => document.querySelector<HTMLElement>(".save-state[role=status]");
  const pause = (ms: number) => act(() => new Promise((resolve) => setTimeout(resolve, ms)));

  it("saves once, 600 ms after the last edit, staying quiet with no bar or idle Saved text", async () => {
    const { requests } = start(() => ({ revision: "rev-2" }));
    await screen.findByDisplayValue("Main");
    expect(saveState()).toBeNull();
    expect(screen.queryByText("Saved")).not.toBeInTheDocument();
    await rename("Co");
    fireEvent.change(screen.getByLabelText("Leader name"), { target: { value: "Code" } });
    expect(saveState()).toBeNull();
    expect(screen.queryByText("Saving…")).not.toBeInTheDocument();
    expect(bar()).not.toBeInTheDocument();
    await pause(300);
    expect(saves(requests)).toHaveLength(0);

    await waitFor(() => expect(saves(requests)).toHaveLength(1), { timeout: 2000 });
    expect(saves(requests)[0]).toEqual({ kind: "saveConfig", config: { leaders: [leader("Code")] }, basedOn: "rev-1" });
    expect(saveState()).toBeNull();
    expect(screen.queryByText("Saved")).not.toBeInTheDocument();
    expect(screen.queryByText("Leader Cuts saved")).not.toBeInTheDocument();
    expect(bar()).not.toBeInTheDocument();
  });

  it("waits while a problem blocks saving and says why", async () => {
    const { requests } = start(() => ({ revision: "rev-2" }));
    await rename("");
    expect(saveState()).toHaveTextContent("Not saved: Name each leader.");
    // The whole reason is on screen, in one wrapping line of text.
    expect(within(saveState() as HTMLElement).getByText("Not saved: Name each leader.")).toHaveClass("save-why");
    // The status says why, so the bar stays down.
    expect(bar()).not.toBeInTheDocument();
    await pause(900);
    expect(saves(requests)).toHaveLength(0);

    fireEvent.change(screen.getByLabelText("Leader name"), { target: { value: "Code" } });
    await waitFor(() => expect(saves(requests)).toHaveLength(1), { timeout: 2000 });
    await waitFor(() => expect(saveState()).toBeNull());
  });

  it("stops after a failed save until the next edit", async () => {
    let fail = true;
    const { requests } = start(() => {
      if (fail) throw new Error("The disk is full.");
      return { revision: "rev-2" };
    });
    await rename("Code");
    await waitFor(() => expect(saveState()).toHaveTextContent("The disk is full."), { timeout: 2000 });
    expect(bar()).not.toBeInTheDocument();
    await pause(900);
    expect(saves(requests)).toHaveLength(1);

    fail = false;
    fireEvent.change(screen.getByLabelText("Leader name"), { target: { value: "Coder" } });
    await waitFor(() => expect(saves(requests)).toHaveLength(2), { timeout: 2000 });
    await waitFor(() => expect(saveState()).toBeNull());
  });

  it("keeps the refusal short when the last good copy's notice already says where leaders.toml is broken", async () => {
    start(() => {
      throw new Error("leaders.toml has a mistake on line 20, column 10: invalid string. Fix it in your editor or with Edit as code; Nimble saves nothing to it until then.");
    }, [{ ...loaded("Main", "rev-1"), recoveredFrom: "leaders.toml has a mistake on line 20, column 10: invalid string." }]);
    await rename("Code");
    await waitFor(() => expect(saveState()).toHaveTextContent("Not saved: fix leaders.toml in your editor or with Edit as code first."), { timeout: 2000 });
    expect(within(saveState() as HTMLElement).getByText("leaders.toml", { selector: "code" })).toBeInTheDocument();
  });

  it("offers Reload by the status after the file changed outside Nimble", async () => {
    const { requests } = start(() => {
      throw new Error("The configuration changed outside Nimble.");
    }, [loaded("Main", "rev-1"), loaded("Outside", "rev-5")]);
    await rename("Code");
    await waitFor(() => expect(saveState()).toHaveTextContent("Not saved: The configuration changed outside Nimble."), { timeout: 2000 });
    await pause(900);
    expect(saves(requests)).toHaveLength(1);
    expect(bar()).not.toBeInTheDocument();

    fireEvent.click(within(saveState() as HTMLElement).getByRole("button", { name: "Reload" }));
    expect(await screen.findByDisplayValue("Outside")).toBeInTheDocument();
    await waitFor(() => expect(saveState()).toBeNull());
  });

  it("keeps typing done while a save runs, then saves it too", async () => {
    let finish: (value: { revision: string }) => void = () => {};
    const { requests } = start(() => new Promise((resolve) => (finish = resolve)));
    await rename("Code");
    await waitFor(() => expect(saves(requests)).toHaveLength(1), { timeout: 2000 });
    fireEvent.change(screen.getByLabelText("Leader name"), { target: { value: "Coder" } });
    await act(async () => finish({ revision: "rev-2" }));
    expect(screen.getByLabelText("Leader name")).toHaveValue("Coder");

    await waitFor(() => expect(saves(requests)).toHaveLength(2), { timeout: 2000 });
    expect(saves(requests)[1]).toEqual({ kind: "saveConfig", config: { leaders: [leader("Coder")] }, basedOn: "rev-2" });
    await act(async () => finish({ revision: "rev-3" }));
    expect(saveState()).toBeNull();
  });
});
