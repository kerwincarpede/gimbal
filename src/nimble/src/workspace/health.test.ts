import { renderHook, waitFor } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { newShellCommand, unavailableTargets, type Action, type AppId } from "../runtime/types";
import { mockCommands } from "../test/mockCommands";
import { healthOf, needsAttention, useHealthChecks } from "./health";

const figmaId: AppId = { kind: "bundleId", id: "com.figma.Desktop" };
const slackId: AppId = { kind: "bundleId", id: "com.tinyspeck.slackmacgap" };
const script = newShellCommand("make dev");

const app = (id: string, appId: AppId): Action => ({ id, label: id, targets: { ...unavailableTargets(), macos: { type: "app", app: appId } } });
const command: Action = { id: "dev", label: "Dev", targets: { ...unavailableTargets(), macos: { type: "command", command: script } } };
const site: Action = { id: "site", label: "Site", targets: { ...unavailableTargets(), macos: { type: "url", url: "https://a.test" } } };

describe("healthOf", () => {
  const installed = new Map([[JSON.stringify(figmaId), false], [JSON.stringify(slackId), true]]);

  it("says an item is off on a platform it is not set up for", () => {
    expect(healthOf(site, "windows", installed)).toEqual({ kind: "off", text: "Not set up on Windows" });
  });

  it("flags a missing app", () => {
    expect(healthOf(app("figma", figmaId), "macos", installed)).toEqual({ kind: "missing", text: "Not installed on this Mac" });
  });

  it("is Ready when installed, not checked yet, a command or another kind", () => {
    const ready = { kind: "ok", text: "Ready" };
    expect(healthOf(app("slack", slackId), "macos", installed)).toEqual(ready);
    expect(healthOf(app("other", { kind: "bundleId", id: "x" }), "macos", installed)).toEqual(ready);
    expect(healthOf(command, "macos", installed)).toEqual(ready);
    expect(healthOf(site, "macos", installed)).toEqual(ready);
  });
});

describe("needsAttention", () => {
  it("is true only for missing apps", () => {
    expect(needsAttention({ kind: "missing", text: "Not installed" })).toBe(true);
    expect(needsAttention({ kind: "ok", text: "Ready" })).toBe(false);
    expect(needsAttention({ kind: "off", text: "Not set up on Linux" })).toBe(false);
  });
});

describe("useHealthChecks", () => {
  it("asks which apps are installed, and nothing about commands", async () => {
    const calls = mockCommands({ workspace_request: () => [false] });
    const { result } = renderHook(() => useHealthChecks([app("figma", figmaId), app("slack", slackId), command, site], "macos"));
    await waitFor(() => expect(result.current.installed.size).toBe(2));
    expect(result.current.installed.get(JSON.stringify(figmaId))).toBe(false);
    // An answer the backend left out counts as installed.
    expect(result.current.installed.get(JSON.stringify(slackId))).toBe(true);
    expect(calls).toEqual([{ cmd: "workspace_request", payload: { request: { kind: "checkApps", apps: [figmaId, slackId] } } }]);
  });

  it("asks nothing when there are no apps", () => {
    const calls = mockCommands({});
    const { result } = renderHook(() => useHealthChecks([site, command], "macos"));
    expect(calls).toEqual([]);
    expect(result.current.installed.size).toBe(0);
  });

  it("keeps everything Ready when the check fails", async () => {
    const calls = mockCommands({
      workspace_request: () => {
        throw new Error("down");
      },
    });
    const { result } = renderHook(() => useHealthChecks([app("figma", figmaId), command], "macos"));
    await waitFor(() => expect(calls).toHaveLength(1));
    await Promise.resolve();
    expect(result.current.installed.size).toBe(0);
  });

  it("ignores answers that arrive after unmounting", async () => {
    let answer: (value: boolean[]) => void = () => {};
    const calls = mockCommands({
      workspace_request: () => new Promise<boolean[]>((resolve) => (answer = resolve)),
    });
    const { result, unmount } = renderHook(() => useHealthChecks([app("figma", figmaId), command], "macos"));
    await waitFor(() => expect(calls).toHaveLength(1));
    unmount();
    answer([false]);
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(result.current.installed.size).toBe(0);
  });
});
