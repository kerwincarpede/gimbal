import { describe, expect, it } from "vitest";
import {
  DEFAULT_HIGHLIGHT,
  PRESETS,
  applyLook,
  applyPreset,
  currentChoice,
  customLook,
  deletePreset,
  hexOf,
  lookOf,
  markColor,
  normalise,
  parseIgnore,
  presetNameProblem,
  radius,
  savePreset,
  tune,
  validColor,
  waylandSnippet,
} from "./highlight";

describe("highlight settings", () => {
  it("starts off with a thin, rounded Frame", () => {
    expect(normalise(undefined)).toEqual(DEFAULT_HIGHLIGHT);
    expect(DEFAULT_HIGHLIGHT).toMatchObject({ enabled: false, mark: "frame", width: 2, roundness: 16, opacity: 100, placement: "outside", presets: [], custom: null });
    expect(currentChoice(DEFAULT_HIGHLIGHT)).toEqual({ kind: "preset", id: "frame" });
    expect(customLook(DEFAULT_HIGHLIGHT)).toBeNull();
  });

  it("fills in what is missing and pulls values back into range", () => {
    const settings = normalise({ enabled: true, mark: "glow", color: "#ABCDEF", width: 40, opacity: 2, dimOthers: 90, blend: -4, roundness: 30, placement: "middle", motion: "bounce", ignore: [" com.apple.Finder ", 3, ""] });
    expect(settings).toMatchObject({ enabled: true, mark: "frame", color: "#abcdef", width: 12, opacity: 10, dimOthers: 60, blend: 0, roundness: 24, placement: "outside", motion: "jump", ignore: ["com.apple.Finder"] });
    expect(normalise({ color: "red", roundness: "round" })).toMatchObject({ color: "accent", roundness: 16 });
    expect(normalise({ roundness: "auto" }).roundness).toBe("auto");
    expect(normalise({ hideWhileMoving: true }).hideWhileMoving).toBe(true);
    expect(normalise({ hideWhileMoving: "yes" }).hideWhileMoving).toBe(false);
    expect(normalise("broken")).toEqual(DEFAULT_HIGHLIGHT);
  });

  it("applies each preset and recognises it, keeping the switch and the ignore list", () => {
    const base = { ...DEFAULT_HIGHLIGHT, enabled: true, ignore: ["Slack"] };
    expect(new Set(PRESETS.map((preset) => JSON.stringify(preset.look))).size).toBe(PRESETS.length);
    for (const preset of PRESETS) {
      const applied = applyPreset(base, preset.id);
      expect(currentChoice(applied)).toEqual({ kind: "preset", id: preset.id });
      expect(applied.enabled).toBe(true);
      expect(applied.ignore).toEqual(["Slack"]);
    }
    expect(applyPreset(base, "spotlight")).toMatchObject({ mark: "frame", width: 1, opacity: 60, dimOthers: 45 });
    expect(applyPreset(base, "corners").color).toBe("desk");
    expect(currentChoice({ ...base, width: 7 })).toEqual({ kind: "custom" });
  });

  it("keeps a tuned look as Custom while presets are tried", () => {
    const tuned = tune(DEFAULT_HIGHLIGHT, { width: 7, color: "#ff8800" });
    expect(currentChoice(tuned)).toEqual({ kind: "custom" });
    expect(customLook(tuned)).toEqual(lookOf(tuned));
    const trying = applyPreset(tuned, "aura");
    expect(currentChoice(trying)).toEqual({ kind: "preset", id: "aura" });
    expect(customLook(trying)).toMatchObject({ width: 7, color: "#ff8800" });
    const back = applyLook(trying, customLook(trying)!);
    expect(lookOf(back)).toEqual(lookOf(tuned));
    // Tuned back onto a preset, Custom has nothing of its own to show.
    expect(customLook(tune(tuned, { width: 2, color: "accent" }))).toBeNull();
    // A look edited by hand into the file is Custom too.
    expect(customLook({ ...DEFAULT_HIGHLIGHT, opacity: 50 })).toMatchObject({ opacity: 50 });
  });

  it("saves, replaces and deletes presets of your own", () => {
    const tuned = tune(DEFAULT_HIGHLIGHT, { mark: "corners", width: 6 });
    const saved = savePreset(tuned, "  Bold corners ");
    expect(saved.presets).toEqual([{ name: "Bold corners", ...lookOf(tuned) }]);
    expect(saved.custom).toBeNull();
    expect(currentChoice(saved)).toEqual({ kind: "saved", name: "Bold corners" });
    expect(customLook(saved)).toBeNull();
    const replaced = savePreset(tune(saved, { width: 8 }), "bold corners");
    expect(replaced.presets).toHaveLength(1);
    expect(replaced.presets[0]).toMatchObject({ name: "bold corners", width: 8 });
    // A built-in name or an empty one is refused.
    expect(savePreset(tuned, "Frame")).toBe(tuned);
    expect(presetNameProblem("frame")).toMatch(/built-in/);
    expect(presetNameProblem("  ")).toMatch(/name/);
    expect(presetNameProblem("x".repeat(40))).toMatch(/32/);
    expect(presetNameProblem("Mine")).toBeNull();
    // Deleting the preset in use keeps its look, as Custom.
    const deleted = deletePreset(replaced, "bold corners");
    expect(deleted.presets).toEqual([]);
    expect(currentChoice(deleted)).toEqual({ kind: "custom" });
    expect(deleted.custom).toMatchObject({ width: 8 });
    // Deleting one not in use leaves the rest alone.
    const two = savePreset(savePreset(tuned, "A"), "B");
    expect(deletePreset(applyPreset(two, "frame"), "A")).toMatchObject({ presets: [expect.objectContaining({ name: "B" })], custom: null });
  });

  it("reads presets and the custom look from the file, skipping broken ones", () => {
    const settings = normalise({
      presets: [{ name: "Mine", mark: "aura", width: 99 }, { name: "mine", mark: "tag" }, { name: "" }, { name: "Frame" }, "broken", { mark: "tag" }],
      custom: { opacity: 40 },
    });
    expect(settings.presets).toEqual([{ ...lookOf(DEFAULT_HIGHLIGHT), name: "Mine", mark: "aura", width: 12 }]);
    expect(settings.custom).toEqual({ ...lookOf(DEFAULT_HIGHLIGHT), opacity: 40 });
    expect(normalise({ presets: "x", custom: [] })).toMatchObject({ presets: [], custom: null });
  });

  it("colours the mark by setting, desk and signal", () => {
    const s = DEFAULT_HIGHLIGHT;
    expect(markColor(s, null)).toBe("var(--accent)");
    expect(markColor({ ...s, color: "system" }, null)).toBe("AccentColor");
    expect(markColor({ ...s, color: "desk" }, "var(--c3)")).toBe("var(--c3)");
    expect(markColor({ ...s, color: "desk" }, "#112233")).toBe("#112233");
    expect(markColor({ ...s, color: "desk" }, null)).toBe("var(--accent)");
    expect(markColor({ ...s, color: "#123456" }, null)).toBe("#123456");
    expect(markColor(s, null, "leader")).toBe("var(--signal)");
    expect(markColor({ ...s, signals: false }, null, "leader")).toBe("var(--accent)");
    expect(validColor("desk")).toBe(true);
    expect(validColor("#12345")).toBe(false);
    expect(hexOf("accent")).toBe("#4b62e3");
    expect(hexOf("#ABCDEF")).toBe("#abcdef");
  });

  it("follows each platform's window corners unless set", () => {
    const auto = { ...DEFAULT_HIGHLIGHT, roundness: "auto" as const };
    expect(radius(auto, "macos")).toBe(10);
    expect(radius(auto, "windows")).toBe(8);
    expect(radius(auto, "linux")).toBe(6);
    expect(radius(DEFAULT_HIGHLIGHT, "windows")).toBe(16);
    expect(radius({ ...DEFAULT_HIGHLIGHT, roundness: 0 }, "macos")).toBe(0);
  });

  it("reads the ignore list one app per line or comma", () => {
    expect(parseIgnore("Slack, zoom\n\n Slack \ncom.apple.Finder")).toEqual(["Slack", "zoom", "com.apple.Finder"]);
  });

  it("writes each supported compositor's snippet from the settings", () => {
    const s = { ...DEFAULT_HIGHLIGHT, color: "#ff8800", width: 3, opacity: 50, dimOthers: 20, roundness: 12 as const };
    expect(waylandSnippet("hyprland", s)).toContain("col.active_border = rgba(ff880080)");
    expect(waylandSnippet("hyprland", s)).toContain("border_size = 3");
    expect(waylandSnippet("hyprland", s)).toContain("dim_strength = 0.20");
    expect(waylandSnippet("hyprland", s)).toContain("rounding = 12");
    expect(waylandSnippet("hyprland", DEFAULT_HIGHLIGHT)).toContain("dim_inactive = false");
    expect(waylandSnippet("sway", s)).toContain("default_border pixel 3");
    expect(waylandSnippet("sway", s)).toContain("client.focused #ff8800");
    expect(waylandSnippet("niri", s)).toContain('active-color "#ff880080"');
    expect(waylandSnippet("niri", DEFAULT_HIGHLIGHT)).toContain("#4b62e3ff");
    expect(waylandSnippet("other", s)).toBeNull();
    expect(waylandSnippet(null, s)).toBeNull();
  });
});
