import { act, renderHook, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { mockCommands, type CommandHandlers } from "../test/mockCommands";
import { CHECK_EVERY_MS, channelName, useUpdates } from "./useUpdates";

function backend(found: () => string | null, more: CommandHandlers = {}) {
  return mockCommands({
    app_info: () => ({ name: "Gimbal", version: "0.4.0" }),
    update_channel: () => "stable",
    set_update_channel: () => null,
    fake_update: () => null,
    check_update: found,
    ...more,
  });
}

const checks = (calls: { cmd: string }[]) => calls.filter((call) => call.cmd === "check_update").length;

afterEach(() => {
  vi.useRealTimers();
});

describe("useUpdates", () => {
  it("knows the version and channel, and offers what the startup check finds", async () => {
    backend(() => "0.5.0");
    const { result } = renderHook(() => useUpdates());
    expect(result.current.state).toBe("checking");
    await waitFor(() => expect(result.current.state).toBe("done"));
    expect(result.current.version).toBe("0.4.0");
    expect(result.current.channel).toBe("stable");
    expect(result.current.available?.version).toBe("0.5.0");
    expect(result.current.prompting).toBe(true);
  });

  it("checks again every few hours, without asking again about a version the user put off", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    let found = "0.5.0";
    const calls = backend(() => found);
    const { result } = renderHook(() => useUpdates());
    await waitFor(() => expect(result.current.prompting).toBe(true));
    act(() => result.current.dismiss());
    expect(result.current.prompting).toBe(false);

    await act(async () => {
      await vi.advanceTimersByTimeAsync(CHECK_EVERY_MS);
    });
    expect(checks(calls)).toBe(2);
    expect(result.current.prompting).toBe(false);

    found = "0.6.0";
    await act(async () => {
      await vi.advanceTimersByTimeAsync(CHECK_EVERY_MS);
    });
    await waitFor(() => expect(result.current.available?.version).toBe("0.6.0"));
    expect(result.current.prompting).toBe(true);
  });

  it("asks again when the user checks, and the prompt can be reopened", async () => {
    backend(() => "0.5.0");
    const { result } = renderHook(() => useUpdates());
    await waitFor(() => expect(result.current.prompting).toBe(true));
    act(() => result.current.dismiss());
    act(() => result.current.showPrompt());
    expect(result.current.prompting).toBe(true);
    act(() => result.current.dismiss());
    await act(() => result.current.check());
    expect(result.current.prompting).toBe(true);
  });

  it("saves a new channel, forgets the old offer and checks the new one", async () => {
    let found: string | null = null;
    const calls = backend(() => found);
    const { result } = renderHook(() => useUpdates());
    await waitFor(() => expect(result.current.state).toBe("done"));
    found = "0.5.0";
    await act(() => result.current.setChannel("edge"));
    expect(result.current.channel).toBe("edge");
    expect(result.current.available?.version).toBe("0.5.0");
    expect(calls).toContainEqual({ cmd: "set_update_channel", payload: { channel: "edge" } });
    expect(checks(calls)).toBe(2);
  });

  it("keeps the channel when it cannot be saved", async () => {
    backend(() => null, {
      set_update_channel: () => {
        throw "Could not save the update channel: read-only";
      },
    });
    const { result } = renderHook(() => useUpdates());
    await waitFor(() => expect(result.current.state).toBe("done"));
    await act(() => expect(result.current.setChannel("edge")).rejects.toBe("Could not save the update channel: read-only"));
    expect(result.current.channel).toBe("stable");
  });

  it("says why a check failed, and offers nothing", async () => {
    backend(() => {
      throw "Could not check for updates: offline";
    });
    const { result } = renderHook(() => useUpdates());
    await waitFor(() => expect(result.current.state).toBe("failed"));
    expect(result.current.error).toBe("Could not check for updates: offline");
    expect(result.current.prompting).toBe(false);
  });

  it("falls back to Stable when the channel cannot be read", async () => {
    backend(() => null, {
      update_channel: () => {
        throw new Error("no channel");
      },
    });
    const { result } = renderHook(() => useUpdates());
    await waitFor(() => expect(result.current.channel).toBe("stable"));
  });

  it("names the channels", () => {
    expect(channelName("stable")).toBe("Stable");
    expect(channelName("edge")).toBe("Edge");
  });
});
