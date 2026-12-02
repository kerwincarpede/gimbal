import { renderHook, waitFor } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import type { Action, AppId, Target } from "../runtime/types";
import { mockCommands } from "../test/mockCommands";
import { EXCLUDED_LABEL, appKey, isExcludedItem, useExcludedApps } from "./rules";

const OFF: Target = { type: "unavailable" };

function appItem(id: string, label: string, app: AppId): Action {
  return { id, label, targets: { macos: { type: "app", app }, windows: OFF, linux: OFF } };
}

const grabit = appItem("grabit", "Grab-it", { kind: "bundleId", id: "com.grabit.app" });
// A label the user typed to match an excluded app's name must not count.
const renamed = appItem("notes", "Grab-it", { kind: "bundleId", id: "com.apple.Notes" });
const folder: Action = {
  id: "docs",
  label: "Grab-it",
  targets: { macos: { type: "folder", path: "~/Grab-it" }, windows: OFF, linux: OFF },
};

describe("excluded Bench items", () => {
  it("keys apps by kind and identity", () => {
    expect(appKey({ kind: "bundleId", id: "com.grabit.app" })).toBe("bundleId:com.grabit.app");
    expect(appKey({ kind: "exe", path: "C:\\Tools\\GrabIt.exe" })).toBe("exe:C:\\Tools\\GrabIt.exe");
    expect(EXCLUDED_LABEL).toBe("Excluded · not positioned");
  });

  it("marks only items whose app the backend excluded, on their own platform", () => {
    const excluded = new Set(["bundleId:com.grabit.app"]);
    expect(isExcludedItem(excluded, "macos", grabit)).toBe(true);
    expect(isExcludedItem(excluded, "windows", grabit)).toBe(false);
    expect(isExcludedItem(excluded, "macos", renamed)).toBe(false);
    expect(isExcludedItem(excluded, "macos", folder)).toBe(false);
  });

  it("asks the backend once per set of apps and never sends labels", async () => {
    const calls = mockCommands({
      workspace_request: ({ request }) => {
        if (request.kind !== "excludedApps") throw new Error(`Unexpected ${request.kind}`);
        return request.apps.map((app) => app.kind === "bundleId" && app.id === "com.grabit.app");
      },
    });
    const { result } = renderHook(() => useExcludedApps("macos", [grabit, renamed, folder, grabit]));
    await waitFor(() => expect(result.current.has("bundleId:com.grabit.app")).toBe(true));
    expect(result.current.has("bundleId:com.apple.Notes")).toBe(false);
    expect(calls).toEqual([
      { cmd: "workspace_request", payload: { request: { kind: "excludedApps", apps: [{ kind: "bundleId", id: "com.apple.Notes" }, { kind: "bundleId", id: "com.grabit.app" }] } } },
    ]);
  });

  it("asks nothing without apps and treats a failed check as nothing excluded", async () => {
    const calls = mockCommands({
      workspace_request: () => {
        throw new Error("unavailable");
      },
    });
    const none = renderHook(() => useExcludedApps("macos", [folder]));
    expect(none.result.current.size).toBe(0);
    expect(calls).toEqual([]);
    const failed = renderHook(() => useExcludedApps("macos", [grabit]));
    await waitFor(() => expect(calls).toHaveLength(1));
    expect(failed.result.current.size).toBe(0);
  });
});
