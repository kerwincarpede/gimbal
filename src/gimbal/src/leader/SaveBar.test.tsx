import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { ToastProvider } from "../app/toasts";
import { mockCommands } from "../test/mockCommands";
import type { LeaderRequest } from "./api";
import SaveBar from "./SaveBar";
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

describe("SaveBar", () => {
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

  it("offers Reload after the file changed outside Gimbal", async () => {
    const { requests } = start(() => {
      throw new Error("The configuration changed outside Gimbal.");
    }, [loaded("Main", "rev-1"), loaded("Outside", "rev-5")]);
    await rename("Code");
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("The configuration changed outside Gimbal. Reload to get the latest");
    expect(screen.queryByRole("button", { name: "Save" })).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Reload" }));
    expect(await screen.findByDisplayValue("Outside")).toBeInTheDocument();
    await waitFor(() => expect(bar()).not.toBeInTheDocument());
    expect(requests().filter(({ kind }) => kind === "load")).toHaveLength(2);
  });
});
