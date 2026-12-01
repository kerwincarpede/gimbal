import { renderHook, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it } from "vitest";
import { mockCommands } from "../test/mockCommands";
import type { InstalledApp } from "./api";
import { APP_ID_HELP, forgetInstalledApps, initials, installedApps, manualAppId, tileTone, useInstalledApps } from "./apps";

const apps: InstalledApp[] = [{ name: "Figma", app: { kind: "bundleId", id: "com.figma.Desktop" } }];

beforeEach(() => forgetInstalledApps());

describe("installedApps", () => {
  it("asks the backend once per window", async () => {
    const calls = mockCommands({ workspace_request: () => apps });
    await expect(installedApps()).resolves.toEqual(apps);
    await expect(installedApps()).resolves.toEqual(apps);
    expect(calls).toEqual([{ cmd: "workspace_request", payload: { request: { kind: "apps" } } }]);
  });

  it("asks again after forgetting", async () => {
    const calls = mockCommands({ workspace_request: () => apps });
    await installedApps();
    forgetInstalledApps();
    await installedApps();
    expect(calls).toHaveLength(2);
  });

  it("gives an empty list on failure and asks again next time", async () => {
    let fail = true;
    const calls = mockCommands({
      workspace_request: () => {
        if (fail) throw new Error("no apps");
        return apps;
      },
    });
    await expect(installedApps()).resolves.toEqual([]);
    fail = false;
    await expect(installedApps()).resolves.toEqual(apps);
    expect(calls).toHaveLength(2);
  });
});

describe("useInstalledApps", () => {
  it("is null while loading, then the apps", async () => {
    mockCommands({ workspace_request: () => apps });
    const { result } = renderHook(() => useInstalledApps());
    expect(result.current).toBeNull();
    await waitFor(() => expect(result.current).toEqual(apps));
  });

  it("ignores an answer that arrives after unmounting", async () => {
    mockCommands({ workspace_request: () => apps });
    const { result, unmount } = renderHook(() => useInstalledApps());
    unmount();
    await installedApps();
    expect(result.current).toBeNull();
  });
});

describe("initials", () => {
  it("takes two letters of one word, or the first letters of two capitalised words", () => {
    expect(initials("Figma")).toBe("Fi");
    expect(initials("Visual Studio Code")).toBe("VS");
    expect(initials("slack")).toBe("Sl");
    expect(initials("iTerm two")).toBe("IT");
    expect(initials("  ")).toBe("?");
  });
});

describe("tileTone", () => {
  it("is 1–6 and the same for the same name in any case", () => {
    const tone = tileTone("Figma");
    expect(tone).toBeGreaterThanOrEqual(1);
    expect(tone).toBeLessThanOrEqual(6);
    expect(tileTone("FIGMA")).toBe(tone);
    expect(tileTone("")).toBe(1);
  });
});

describe("manualAppId", () => {
  it("makes the app ID kind each platform uses", () => {
    expect(manualAppId(" com.figma.Desktop ", "macos")).toEqual({ kind: "bundleId", id: "com.figma.Desktop" });
    expect(manualAppId("org.gnome.Nautilus.desktop", "linux")).toEqual({ kind: "desktopId", id: "org.gnome.Nautilus" });
    expect(manualAppId("C:\\Apps\\Run.EXE", "windows")).toEqual({ kind: "exe", path: "C:\\Apps\\Run.EXE" });
    expect(manualAppId("tools/run", "windows")).toEqual({ kind: "exe", path: "tools/run" });
    expect(manualAppId("Microsoft.WindowsTerminal_8wekyb3d8bbwe!App", "windows")).toEqual({
      kind: "aumid",
      id: "Microsoft.WindowsTerminal_8wekyb3d8bbwe!App",
    });
  });

  it("explains the hand-entered ID on each platform", () => {
    expect(APP_ID_HELP.macos).toContain("Bundle ID");
  });
});
