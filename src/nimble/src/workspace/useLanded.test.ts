import { emit } from "@tauri-apps/api/event";
import { act, renderHook, waitFor } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { mockCommands } from "../test/mockCommands";
import { ACTIVATION_EVENT, type Activation, type ActivationState } from "./api";
import { useLanded } from "./useLanded";

const run = (state: ActivationState): Activation => ({ id: 1, profileName: "Desk", state, items: [] });

/** Lets `listen` register before the test emits. */
const settle = () => act(() => new Promise((resolve) => setTimeout(resolve, 0)));

function start(states: (ActivationState | null)[]) {
  let next = 0;
  const calls = mockCommands({
    workspace_request: ({ request }) => {
      if (request.kind !== "activation") throw new Error(`Unexpected ${request.kind}`);
      const state = states[Math.min(next++, states.length - 1)];
      return state ? run(state) : null;
    },
  });
  return { calls, hook: renderHook(() => useLanded()) };
}

describe("useLanded", () => {
  it("counts each run that finishes, wherever it started", async () => {
    const { hook } = start(["running", "finished", "running", "finished"]);
    await settle();
    expect(hook.result.current).toBe(0);

    await act(() => emit(ACTIVATION_EVENT));
    await act(() => emit(ACTIVATION_EVENT));
    await waitFor(() => expect(hook.result.current).toBe(1));

    await act(() => emit(ACTIVATION_EVENT));
    await act(() => emit(ACTIVATION_EVENT));
    await waitFor(() => expect(hook.result.current).toBe(2));
  });

  it("does not count a run that was cancelled or has gone", async () => {
    const { hook, calls } = start(["cancelling", "cancelled", null]);
    await settle();
    for (let i = 0; i < 3; i++) await act(() => emit(ACTIVATION_EVENT));
    await waitFor(() => expect(calls.filter((call) => call.cmd === "workspace_request")).toHaveLength(3));
    expect(hook.result.current).toBe(0);
  });

  it("stays quiet when the status cannot be read", async () => {
    mockCommands({});
    const { result } = renderHook(() => useLanded());
    await settle();
    await act(() => emit(ACTIVATION_EVENT));
    await settle();
    expect(result.current).toBe(0);
  });

  it("stops listening once unmounted", async () => {
    const { hook, calls } = start(["finished"]);
    await settle();
    hook.unmount();
    await settle();
    await act(() => emit(ACTIVATION_EVENT));
    await settle();
    expect(calls.filter((call) => call.cmd === "workspace_request")).toHaveLength(0);
  });
});
