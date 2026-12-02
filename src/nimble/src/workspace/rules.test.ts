import { describe, expect, it } from "vitest";
import type { Action, Target } from "../runtime/types";
import { EXCLUDED_LABEL, isExcludedApp, isExcludedItem, ruleMatchesApp, rulePlatform } from "./rules";

const OFF: Target = { type: "unavailable" };

describe("app placement rule matching", () => {
  it("qualifies rules by platform and rejects cross-platform matches", () => {
    expect(rulePlatform({ bundleId: "com.example.App" })).toBe("macos");
    expect(rulePlatform({ appName: "Grab-it" })).toBe("macos");
    expect(rulePlatform({ exe: "notepad.exe" })).toBe("windows");
    expect(rulePlatform({ aumid: "Vendor.App_123!App" })).toBe("windows");
    expect(rulePlatform({ desktopId: "org.example.App" })).toBe("linux");
    expect(rulePlatform({ wmClass: "Alacritty" })).toBe("linux");
    expect(rulePlatform({ platform: "windows", exe: "app.exe" })).toBe("windows");
    expect(rulePlatform({ bundleId: "a", exe: "b.exe" })).toBeNull();
    expect(rulePlatform({})).toBeNull();

    // A macOS rule never matches on Windows or Linux.
    expect(ruleMatchesApp({ bundleId: "com.example.App" }, "linux", { kind: "desktopId", id: "com.example.App" })).toBe(false);
    expect(ruleMatchesApp({ exe: "app.exe" }, "macos", { kind: "bundleId", id: "com.example.App" }, "app.exe")).toBe(false);
    expect(ruleMatchesApp({ desktopId: "org.example.App" }, "windows", { kind: "exe", path: "C:\\org.example.App.exe" })).toBe(false);
  });

  it("matches macOS by exact bundle ID or app name", () => {
    const app = { kind: "bundleId" as const, id: "com.grabit.app" };
    expect(isExcludedApp([{ bundleId: "com.grabit.app" }], "macos", app, "Grab-it")).toBe(true);
    expect(isExcludedApp([{ bundleId: "com.grabit" }], "macos", app, "Grab-it")).toBe(false);
    expect(isExcludedApp([{ appName: "grab-it" }], "macos", app, "Grab-it")).toBe(true);
    expect(isExcludedApp([{ appName: "Grab" }], "macos", app, "Grab-it")).toBe(false);
    expect(ruleMatchesApp({ bundleId: "com.grabit.app" }, "macos", { kind: "desktopId", id: "com.grabit.app" })).toBe(false);
  });

  it("matches Windows by exact executable path, bare exe filename, or AUMID", () => {
    const exe = { kind: "exe" as const, path: "C:\\Program Files\\Tool\\GrabIt.exe" };
    const aumid = { kind: "aumid" as const, id: "Vendor.GrabIt_8wekyb3d8bbwe!App" };
    expect(isExcludedApp([{ exe: "C:/Program Files/Tool/grabit.exe" }], "windows", exe)).toBe(true);
    expect(isExcludedApp([{ exe: "grabit.exe" }], "windows", exe)).toBe(true);
    expect(isExcludedApp([{ exe: "C:\\Other\\GrabIt.exe" }], "windows", exe)).toBe(false);
    expect(isExcludedApp([{ exe: "   " }], "windows", exe)).toBe(false);
    expect(isExcludedApp([{ aumid: "Vendor.GrabIt_8wekyb3d8bbwe!App" }], "windows", aumid)).toBe(true);
    expect(isExcludedApp([{ aumid: "Vendor.GrabIt" }], "windows", aumid)).toBe(false);
    expect(ruleMatchesApp({ exe: "GrabIt.exe" }, "windows", { kind: "bundleId", id: "GrabIt.exe" })).toBe(false);
  });

  it("matches Linux by exact desktop ID or WM_CLASS", () => {
    const desktop = { kind: "desktopId" as const, id: "org.example.GrabIt.desktop" };
    expect(isExcludedApp([{ desktopId: "org.example.GrabIt" }], "linux", desktop)).toBe(true);
    expect(isExcludedApp([{ desktopId: "org.example.GrabIt.desktop" }], "linux", { kind: "desktopId", id: "org.example.GrabIt" })).toBe(true);
    expect(isExcludedApp([{ desktopId: "org.example.Grab" }], "linux", desktop)).toBe(false);
    expect(isExcludedApp([{ wmClass: "GrabIt" }], "linux", desktop, undefined, "GrabIt")).toBe(true);
    expect(isExcludedApp([{ wmClass: "grabit" }], "linux", desktop, undefined, "GrabIt")).toBe(false);
    expect(ruleMatchesApp({ desktopId: "org.example.GrabIt" }, "linux", { kind: "exe", path: "GrabIt" })).toBe(false);
  });

  it("checks Bench items and ignores non-app targets", () => {
    const appItem: Action = {
      id: "grabit",
      label: "Grab-it",
      targets: { macos: { type: "app", app: { kind: "bundleId", id: "com.grabit.app" } }, windows: OFF, linux: OFF },
    };
    const folderItem: Action = {
      id: "docs",
      label: "Grab-it",
      targets: { macos: { type: "folder", path: "~/Grab-it" }, windows: OFF, linux: OFF },
    };
    const rules = [{ bundleId: "com.grabit.app" }, { bundleId: "com.grabit.app" }];
    expect(isExcludedItem(rules, "macos", appItem)).toBe(true);
    expect(isExcludedItem(rules, "windows", appItem)).toBe(false);
    expect(isExcludedItem([{ appName: "Grab-it" }], "macos", folderItem)).toBe(false);
    expect(EXCLUDED_LABEL).toBe("Excluded · not positioned");
  });
});
