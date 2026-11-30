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
  const trusted = new Map([[JSON.stringify(script), false]]);

  it("says an item is off on a platform it is not set up for", () => {
    expect(healthOf(site, "windows", installed, trusted)).toEqual({ kind: "off", text: "Not set up on Windows" });
  });

  it("flags a missing app and an untrusted command", () => {
    expect(healthOf(app("figma", figmaId), "macos", installed, trusted)).toEqual({ kind: "missing", text: "Not installed on this Mac" });
    expect(healthOf(command, "macos", installed, trusted)).toEqual({ kind: "untrusted", text: "Not trusted yet" });
  });

  it("is Ready when installed, trusted, not checked yet, or another kind", () => {
    const ready = { kind: "ok", text: "Ready" };
    expect(healthOf(app("slack", slackId), "macos", installed, trusted)).toEqual(ready);
    expect(healthOf(app("other", { kind: "bundleId", id: "x" }), "macos", installed, trusted)).toEqual(ready);
    expect(healthOf(command, "macos", installed, new Map())).toEqual(ready);
    expect(healthOf(site, "macos", installed, trusted)).toEqual(ready);
  });
});

describe("needsAttention", () => {
  it("is true only for missing apps and untrusted commands", () => {
    expect(needsAttention({ kind: "missing", text: "Not installed" })).toBe(true);
    expect(needsAttention({ kind: "untrusted", text: "Not trusted yet" })).toBe(true);
    expect(needsAttention({ kind: "ok", text: "Ready" })).toBe(false);
    expect(needsAttention({ kind: "off", text: "Not set up on Linux" })).toBe(false);
  });
});

describe("useHealthChecks", () => {
  it("asks which apps are installed and which commands are trusted", async () => {
    const calls = mockCommands({
      workspace_request: () => [false],
      runtime_request: () => true,
    });
    const { result } = renderHook(() => useHealthChecks([app("figma", figmaId), app("slack", slackId), command, site], "macos"));
    await waitFor(() => expect(result.current.installed.size).toBe(2));
    await waitFor(() => expect(result.current.trusted.size).toBe(1));
    expect(result.current.installed.get(JSON.stringify(figmaId))).toBe(false);
    // An answer the backend left out counts as installed.
    expect(result.current.installed.get(JSON.stringify(slackId))).toBe(true);
    expect(result.current.trusted.get(JSON.stringify(script))).toBe(true);
    expect(calls).toContainEqual({ cmd: "workspace_request", payload: { request: { kind: "checkApps", apps: [figmaId, slackId] } } });
    expect(calls).toContainEqual({ cmd: "runtime_request", payload: { request: { kind: "isTrusted", command: script } } });
  });

  it("asks nothing when there are no apps or commands", () => {
    const calls = mockCommands({});
    const { result } = renderHook(() => useHealthChecks([site], "macos"));
    expect(calls).toEqual([]);
    expect(result.current.installed.size).toBe(0);
  });

  it("asks again when refreshed", async () => {
    const calls = mockCommands({ workspace_request: () => [true], runtime_request: () => false });
    const { rerender } = renderHook(({ refresh }) => useHealthChecks([app("figma", figmaId), command], "macos", refresh), {
      initialProps: { refresh: 0 },
    });
    await waitFor(() => expect(calls).toHaveLength(2));
    rerender({ refresh: 1 });
    await waitFor(() => expect(calls).toHaveLength(4));
  });

  it("keeps everything Ready when the checks fail", async () => {
    const calls = mockCommands({
      workspace_request: () => {
        throw new Error("down");
      },
      runtime_request: () => {
        throw new Error("down");
      },
    });
    const { result } = renderHook(() => useHealthChecks([app("figma", figmaId), command], "macos"));
    await waitFor(() => expect(calls).toHaveLength(2));
    await Promise.resolve();
    expect(result.current.installed.size).toBe(0);
    expect(result.current.trusted.size).toBe(0);
  });

  it("ignores answers that arrive after unmounting", async () => {
    let answer: (value: boolean[]) => void = () => {};
    let trust: (value: boolean) => void = () => {};
    const calls = mockCommands({
      workspace_request: () => new Promise<boolean[]>((resolve) => (answer = resolve)),
      runtime_request: () => new Promise<boolean>((resolve) => (trust = resolve)),
    });
    const { result, unmount } = renderHook(() => useHealthChecks([app("figma", figmaId), command], "macos"));
    await waitFor(() => expect(calls).toHaveLength(2));
    unmount();
    answer([false]);
    trust(false);
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(result.current.installed.size).toBe(0);
    expect(result.current.trusted.size).toBe(0);
  });
});
