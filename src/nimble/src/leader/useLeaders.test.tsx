import { emit } from "@tauri-apps/api/event";
import { act, renderHook, waitFor } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { CONFIG_CHANGED_EVENT } from "../runtime/api";
import { mockCommands } from "../test/mockCommands";
import { TRIGGER_STATUS_EVENT, type LeaderRequest } from "./api";
import type { Leader, LeaderConfig, LeaderStatus, LoadedConfig } from "./types";
import { useLeaderStore } from "./useLeaders";

function status(error: string | null = null): LeaderStatus {
  return { error, suggestions: ["MetaRight"], nativeInput: true, portal: { state: "notUsed" } };
}

function leader(name: string): Leader {
  return { id: "main", name, trigger: { key: "MetaRight", mode: "tap", holdMs: 300 }, helpMode: "delayed", helpDelayMs: 2000, items: [] };
}

const config = (name: string): LeaderConfig => ({ leaders: [leader(name)] });

interface Backend {
  load?: () => LoadedConfig | Promise<LoadedConfig>;
  status?: () => LeaderStatus;
  save?: () => { revision: string };
  revision?: () => string;
}

function start(backend: Backend = {}) {
  let loads = 0;
  const calls = mockCommands({
    leader_request: ({ request }) => {
      if (request.kind === "status") return (backend.status ?? (() => status()))();
      if (request.kind === "load") {
        loads += 1;
        return (backend.load ?? (() => ({ config: config("Main"), revision: "rev-1", recoveredFrom: null })))();
      }
      if (request.kind === "saveConfig") return (backend.save ?? (() => ({ revision: "rev-2" })))();
      throw new Error(`Unexpected ${request.kind}`);
    },
    runtime_request: ({ request }) => {
      if (request.kind === "revision") return (backend.revision ?? (() => "rev-1"))();
      throw new Error(`Unexpected ${request.kind}`);
    },
  });
  const hook = renderHook(() => useLeaderStore());
  const requests = () => calls.filter(({ cmd }) => cmd === "leader_request").map(({ payload }) => (payload as { request: LeaderRequest }).request);
  const runtimeKinds = () => calls.filter(({ cmd }) => cmd === "runtime_request").map(({ payload }) => (payload as { request: { kind: string } }).request.kind);
  return { ...hook, requests, runtimeKinds, loads: () => loads };
}

async function loadedStore(backend: Backend = {}) {
  const store = start(backend);
  await waitFor(() => expect(store.result.current.config).not.toBeNull());
  await waitFor(() => expect(store.result.current.status).not.toBeNull());
  return store;
}

describe("useLeaderStore", () => {
  it("loads the leaders and their status", async () => {
    const { result } = await loadedStore({ load: () => ({ config: config("Main"), revision: "rev-1", recoveredFrom: "leaders.bak" }) });
    expect(result.current.config).toEqual(config("Main"));
    expect(result.current.saved).toBe(result.current.config);
    expect(result.current.status?.suggestions).toEqual(["MetaRight"]);
    expect(result.current.recoveredFrom).toBe("leaders.bak");
    expect(result.current.dirty).toBe(false);
    expect(result.current.error).toBeNull();
  });

  it("reports a load that fails, and cannot save without a revision", async () => {
    const { result, requests } = start({
      load: () => {
        throw new Error("The file is unreadable.");
      },
    });
    await waitFor(() => expect(result.current.error).toContain("The file is unreadable."));
    expect(result.current.config).toBeNull();
    let saved = true;
    await act(async () => {
      saved = await result.current.save(config("Code"));
    });
    expect(saved).toBe(false);
    expect(requests().some(({ kind }) => kind === "saveConfig")).toBe(false);
  });

  it("keeps edits as a draft until Save, which names the revision it is based on", async () => {
    const { result, requests } = await loadedStore({ save: () => ({ revision: "rev-2" }) });
    act(() => result.current.edit(config("Code")));
    expect(result.current.dirty).toBe(true);
    expect(result.current.saved).toEqual(config("Main"));

    let saved = false;
    await act(async () => {
      saved = await result.current.save();
    });
    expect(saved).toBe(true);
    expect(result.current.dirty).toBe(false);
    expect(result.current.saved).toEqual(config("Code"));

    // The next save is based on the revision the first one produced.
    await act(async () => {
      await result.current.save(config("Again"));
    });
    const saves = requests().filter((request) => request.kind === "saveConfig");
    expect(saves).toEqual([
      { kind: "saveConfig", config: config("Code"), basedOn: "rev-1" },
      { kind: "saveConfig", config: config("Again"), basedOn: "rev-2" },
    ]);
    expect(result.current.config).toEqual(config("Again"));
  });

  it("discards edits", async () => {
    const { result } = await loadedStore();
    act(() => result.current.edit(config("Code")));
    act(() => result.current.discard());
    expect(result.current.dirty).toBe(false);
    expect(result.current.config).toEqual(config("Main"));
  });

  it("marks the file changed outside Nimble when a save says so", async () => {
    const { result } = await loadedStore({
      save: () => {
        throw new Error("The configuration changed outside Nimble.");
      },
    });
    act(() => result.current.edit(config("Code")));
    let saved = true;
    await act(async () => {
      saved = await result.current.save();
    });
    expect(saved).toBe(false);
    expect(result.current.changedOutside).toBe(true);
    expect(result.current.error).toContain("changed outside Nimble");
    expect(result.current.saving).toBe(false);
    // Editing clears the message but not the block.
    act(() => result.current.edit(config("Code 2")));
    expect(result.current.error).toBeNull();
    expect(result.current.changedOutside).toBe(true);
  });

  it("follows an outside change when there are no edits, and blocks saving when there are", async () => {
    let revision = "rev-1";
    let name = "Main";
    const { result, loads } = await loadedStore({ load: () => ({ config: config(name), revision, recoveredFrom: null }) });
    expect(loads()).toBe(1);

    // Its own revision is not an outside change.
    await act(() => emit(CONFIG_CHANGED_EVENT, { revision: "rev-1" }));
    expect(loads()).toBe(1);

    revision = "rev-2";
    name = "Outside";
    await act(() => emit(CONFIG_CHANGED_EVENT, { revision: "rev-2" }));
    await waitFor(() => expect(result.current.config).toEqual(config("Outside")));
    expect(loads()).toBe(2);

    act(() => result.current.edit(config("Mine")));
    revision = "rev-3";
    name = "Changed";
    await act(() => emit(CONFIG_CHANGED_EVENT, { revision: "rev-3" }));
    await waitFor(() => expect(result.current.changedOutside).toBe(true));
    expect(result.current.config).toEqual(config("Mine"));
    expect(loads()).toBe(3);

    // Reload takes the latest and lifts the block.
    revision = "rev-4";
    name = "Latest";
    act(() => result.current.reload());
    await waitFor(() => expect(result.current.config).toEqual(config("Latest")));
    expect(result.current.changedOutside).toBe(false);
    expect(result.current.dirty).toBe(false);
  });

  it("keeps edits when another part of the file was saved, and saves them on the new revision", async () => {
    let revision = "rev-1";
    const { result, requests } = await loadedStore({ load: () => ({ config: config("Main"), revision, recoveredFrom: null }) });
    act(() => result.current.edit(config("Mine")));
    // A workspace save changes the file's revision but not the leaders.
    revision = "rev-2";
    await act(() => emit(CONFIG_CHANGED_EVENT, { revision: "rev-2" }));
    await waitFor(() => expect(requests().filter(({ kind }) => kind === "load")).toHaveLength(2));
    expect(result.current.changedOutside).toBe(false);
    expect(result.current.config).toEqual(config("Mine"));
    await act(async () => {
      await result.current.save();
    });
    expect(requests()).toContainEqual({ kind: "saveConfig", config: config("Mine"), basedOn: "rev-2" });
  });

  it("reports a file broken outside Nimble while there are edits, and saves them once it is fixed", async () => {
    let revision = "rev-1";
    let recoveredFrom: string | null = null;
    let broken = false;
    const { result } = await loadedStore({
      load: () => ({ config: config("Main"), revision, recoveredFrom }),
      save: () => {
        if (broken) throw new Error("leaders.toml has a mistake on line 9, column 1: invalid string.");
        return { revision: "rev-4" };
      },
    });
    act(() => result.current.edit(config("Mine")));
    // Broken outside Nimble: the last good copy loads, so the leaders look unchanged.
    revision = "rev-2";
    recoveredFrom = "leaders.toml has a mistake on line 9, column 1: invalid string.";
    broken = true;
    await act(() => emit(CONFIG_CHANGED_EVENT, { revision: "rev-2" }));
    await waitFor(() => expect(result.current.recoveredFrom).toContain("line 9"));
    expect(result.current.changedOutside).toBe(false);
    await act(async () => {
      await result.current.save();
    });
    expect(result.current.error).toContain("has a mistake");
    expect(result.current.dirty).toBe(true);

    // Fixed again: the notice goes and the refused save may try again.
    revision = "rev-3";
    recoveredFrom = null;
    broken = false;
    await act(() => emit(CONFIG_CHANGED_EVENT, { revision: "rev-3" }));
    await waitFor(() => expect(result.current.recoveredFrom).toBeNull());
    expect(result.current.error).toBeNull();
    let saved = false;
    await act(async () => {
      saved = await result.current.save();
    });
    expect(saved).toBe(true);
  });

  it("does not flag its own save's announcement as an outside change", async () => {
    let revision = "rev-1";
    let name = "Main";
    const { result } = await loadedStore({
      load: () => ({ config: config(name), revision, recoveredFrom: null }),
      save: () => ({ revision: "rev-2" }),
    });
    act(() => result.current.edit(config("Mine")));
    // The event can arrive before the save replies; by the time its load
    // returns, the save has already moved to the same revision.
    revision = "rev-2";
    name = "Mine";
    await act(async () => {
      const saving = result.current.save();
      await emit(CONFIG_CHANGED_EVENT, { revision: "rev-2" });
      await saving;
    });
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(result.current.changedOutside).toBe(false);
    expect(result.current.dirty).toBe(false);
  });

  it("ignores an outside change before the first load", async () => {
    let finish: (value: LoadedConfig) => void = () => {};
    const { result, loads } = start({ load: () => new Promise((resolve) => (finish = resolve)) });
    await waitFor(() => expect(loads()).toBe(1));
    await act(() => emit(CONFIG_CHANGED_EVENT, { revision: "rev-9" }));
    await act(() => emit(CONFIG_CHANGED_EVENT));
    expect(loads()).toBe(1);
    await act(async () => finish({ config: config("Main"), revision: "rev-1", recoveredFrom: null }));
    expect(result.current.config).toEqual(config("Main"));
  });

  it("refreshes its status when the trigger status changes", async () => {
    let error: string | null = null;
    const { result } = await loadedStore({ status: () => status(error) });
    expect(result.current.status?.error).toBeNull();
    error = "Another app took Right ⌘.";
    await act(() => emit(TRIGGER_STATUS_EVENT, null));
    await waitFor(() => expect(result.current.status?.error).toBe("Another app took Right ⌘."));
  });

  it("checks the revision when the window gets focus", async () => {
    let revision = "rev-1";
    let name = "Main";
    let error: string | null = null;
    const { result, loads, runtimeKinds } = await loadedStore({
      load: () => ({ config: config(name), revision, recoveredFrom: null }),
      revision: () => revision,
      status: () => status(error),
    });

    // Unchanged: nothing reloads, but the status is refreshed.
    error = "Blocked";
    act(() => {
      window.dispatchEvent(new Event("focus"));
    });
    await waitFor(() => expect(runtimeKinds()).toEqual(["revision"]));
    await waitFor(() => expect(result.current.status?.error).toBe("Blocked"));
    expect(loads()).toBe(1);

    // Changed with no edits: it reloads.
    revision = "rev-2";
    name = "Outside";
    act(() => {
      window.dispatchEvent(new Event("focus"));
    });
    await waitFor(() => expect(result.current.config).toEqual(config("Outside")));

    // Changed with edits: it blocks saving.
    act(() => result.current.edit(config("Mine")));
    revision = "rev-3";
    name = "Changed";
    act(() => {
      window.dispatchEvent(new Event("focus"));
    });
    await waitFor(() => expect(result.current.changedOutside).toBe(true));
    expect(result.current.config).toEqual(config("Mine"));
  });

  it("skips the revision check before the first load", async () => {
    const { runtimeKinds, result } = start({
      load: () => {
        throw new Error("Unreadable");
      },
      revision: () => {
        throw new Error("Gone");
      },
    });
    await waitFor(() => expect(result.current.error).toContain("Unreadable"));
    act(() => {
      window.dispatchEvent(new Event("focus"));
    });
    expect(runtimeKinds()).toEqual([]);
  });

  it("survives a failed revision check", async () => {
    const loaded = await loadedStore({
      revision: () => {
        throw new Error("Gone");
      },
    });
    act(() => {
      window.dispatchEvent(new Event("focus"));
    });
    await waitFor(() => expect(loaded.runtimeKinds()).toContain("revision"));
    expect(loaded.result.current.error).toBeNull();
    expect(loaded.result.current.changedOutside).toBe(false);
  });

  it("stops listening when it unmounts", async () => {
    const { unmount, loads, runtimeKinds } = await loadedStore();
    unmount();
    await act(async () => {});
    await act(() => emit(CONFIG_CHANGED_EVENT, { revision: "rev-7" }));
    window.dispatchEvent(new Event("focus"));
    expect(loads()).toBe(1);
    expect(runtimeKinds()).toEqual([]);
  });
});
