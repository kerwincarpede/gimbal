import { describe, expect, it } from "vitest";
import type { InstalledApp } from "../workspace/api";
import {
  filterRows,
  guessField,
  joinNames,
  manualRule,
  otherPlatformRules,
  pendingFor,
  ruleForApp,
  ruleIdText,
  ruleName,
  ruleNamesApp,
  rulePlatform,
  ruleRows,
  rowForApp,
  rowForRule,
  sameRule,
} from "./ruleModel";

const apps: InstalledApp[] = [
  { name: "Rider", app: { kind: "bundleId", id: "com.jetbrains.rider" } },
  { name: "Grab-it", app: { kind: "bundleId", id: "com.grabit.app" } },
  { name: "Calculator", app: { kind: "bundleId", id: "com.apple.calculator" } },
];

const rules = {
  float: [
    { bundleId: "com.jetbrains.rider" },
    { appName: "Calculator" },
    { exe: "rider64.exe" },
  ],
  exclude: [
    { bundleId: "com.grabit.app", label: "Grab-it" },
    { bundleId: "com.grabit.helper", label: "Grab-it" },
    { bundleId: "com.grabit.helper", label: "Grab-it" },
    { bundleId: "us.zoom.xos" },
    { bundleId: "a", exe: "b.exe" },
  ],
};

describe("app rules", () => {
  it("groups this platform's rules into one row per app and names each app", () => {
    const rows = ruleRows(rules, "macos", apps);
    expect(rows.map((row) => [row.kind, row.label, row.ids.map(ruleIdText)])).toEqual([
      ["float", "Rider", ["com.jetbrains.rider"]],
      ["float", "Calculator", ["name: Calculator"]],
      ["exclude", "Grab-it", ["com.grabit.app", "com.grabit.helper"]],
      ["exclude", "us.zoom.xos", ["us.zoom.xos"]],
    ]);
    expect(ruleRows(rules, "windows", null).map((row) => row.label)).toEqual(["rider64.exe"]);
    expect(otherPlatformRules(rules, "macos")).toBe(1);
  });

  it("decides each rule's platform as Rust does", () => {
    expect(rulePlatform({ bundleId: "a" })).toBe("macos");
    expect(rulePlatform({ aumid: "a" })).toBe("windows");
    expect(rulePlatform({ wmClass: "a" })).toBe("linux");
    expect(rulePlatform({ platform: "linux", desktopId: "a" })).toBe("linux");
    expect(rulePlatform({ bundleId: "a", exe: "b" })).toBeNull();
    expect(rulePlatform({})).toBeNull();
  });

  it("finds the rule an installed app already has, preferring Exclude", () => {
    const rows = ruleRows({ float: [{ bundleId: "com.grabit.app" }], exclude: [{ appName: "grab-it" }] }, "macos", apps);
    expect(rowForApp(rows, "macos", apps[1])?.kind).toBe("exclude");
    expect(rowForApp(rows, "macos", apps[0])).toBeUndefined();
    expect(rowForRule(rows, { bundleId: "com.grabit.app" })?.kind).toBe("float");
    expect(rowForRule(rows, { appName: "GRAB-IT" })?.kind).toBe("exclude");
  });

  it("matches installed apps by exact ID on each platform", () => {
    const exe: InstalledApp = { name: "Rider", app: { kind: "exe", path: "C:/Program Files/Rider/rider64.exe" } };
    expect(ruleNamesApp({ exe: "RIDER64.exe" }, "windows", exe)).toBe(true);
    expect(ruleNamesApp({ exe: "C:\\Program Files\\Rider\\rider64.exe" }, "windows", exe)).toBe(true);
    expect(ruleNamesApp({ exe: "D:\\rider64.exe" }, "windows", exe)).toBe(false);
    expect(ruleNamesApp({ aumid: "App!Main" }, "windows", { name: "App", app: { kind: "aumid", id: "App!Main" } })).toBe(true);
    expect(ruleNamesApp({ desktopId: "org.gnome.Calculator.desktop" }, "linux", { name: "Calc", app: { kind: "desktopId", id: "org.gnome.Calculator" } })).toBe(true);
    expect(ruleNamesApp({ wmClass: "rider" }, "linux", { name: "Rider", app: { kind: "desktopId", id: "rider" } })).toBe(false);
    expect(ruleNamesApp({ bundleId: "com.jetbrains.rider" }, "windows", apps[0])).toBe(false);
    expect(ruleName({ wmClass: "rider" }, "linux", null)).toBe("class: rider");
  });

  it("turns app IDs and hand-typed text into rule IDs", () => {
    expect(ruleForApp({ kind: "bundleId", id: "a.b" })).toEqual({ bundleId: "a.b" });
    expect(ruleForApp({ kind: "exe", path: "C:\\a.exe" })).toEqual({ exe: "C:\\a.exe" });
    expect(ruleForApp({ kind: "aumid", id: "x!y" })).toEqual({ aumid: "x!y" });
    expect(ruleForApp({ kind: "desktopId", id: "org.a.desktop" })).toEqual({ desktopId: "org.a" });
    expect(manualRule("  ", "bundleId")).toBeNull();
    expect(manualRule(" org.a.desktop ", "desktopId")).toEqual({ desktopId: "org.a" });
    expect(guessField("com.grabit.helper", "macos")).toBe("bundleId");
    expect(guessField("Grab it", "macos")).toBe("appName");
    expect(guessField("Pkg!App", "windows")).toBe("aumid");
    expect(guessField("grab.exe", "windows")).toBe("exe");
    expect(guessField("jetbrains-rider", "linux")).toBe("wmClass");
    expect(guessField("org.gnome.Calculator", "linux")).toBe("desktopId");
  });

  it("compares rule IDs the way matching does", () => {
    expect(sameRule({ appName: "Calculator" }, { appName: " calculator " })).toBe(true);
    expect(sameRule({ bundleId: "A" }, { bundleId: "a" })).toBe(false);
    expect(sameRule({ bundleId: "a", label: "One" }, { bundleId: "a" })).toBe(true);
    expect(sameRule({ bundleId: "a" }, { appName: "a" })).toBe(false);
  });

  it("filters by text and rule", () => {
    const rows = ruleRows(rules, "macos", apps);
    expect(filterRows(rows, "", "exclude").map((row) => row.label)).toEqual(["Grab-it", "us.zoom.xos"]);
    expect(filterRows(rows, "helper", "all").map((row) => row.label)).toEqual(["Grab-it"]);
    expect(filterRows(rows, "rider", "exclude")).toEqual([]);
  });

  it("finds an app's pending releases and joins names", () => {
    const [grabit] = ruleRows({ float: [], exclude: rules.exclude }, "macos", apps);
    const releases = [
      { bundleId: "com.grabit.helper", appName: "Grab-it Helper", workspace: "Chat", state: "releasing" as const },
      { bundleId: "us.zoom.xos", appName: "zoom.us", workspace: "Chat", state: "blocked" as const },
    ];
    expect(pendingFor(grabit, releases)).toEqual([releases[0]]);
    expect(joinNames(["Chat", "Chat", "Mail", "Code"])).toBe("Chat, Mail and Code");
    expect(joinNames([])).toBe("");
  });
});
