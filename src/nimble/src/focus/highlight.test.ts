import { describe, expect, it } from "vitest";
import {
  DEFAULT_HIGHLIGHT,
  PRESETS,
  applyPreset,
  hexOf,
  markColor,
  matchingPreset,
  normalise,
  parseIgnore,
  radius,
  resetHighlight,
  validColor,
  waylandSnippet,
} from "./highlight";

describe("highlight settings", () => {
  it("starts off with the Frame design", () => {
    expect(normalise(undefined)).toEqual(DEFAULT_HIGHLIGHT);
    expect(DEFAULT_HIGHLIGHT.enabled).toBe(false);
    expect(matchingPreset(DEFAULT_HIGHLIGHT)).toBe("frame");
  });

  it("fills in what is missing and pulls values back into range", () => {
    const settings = normalise({ enabled: true, mark: "glow", color: "#ABCDEF", width: 40, opacity: 2, dimOthers: 90, blend: -4, roundness: 30, placement: "middle", motion: "bounce", ignore: [" com.apple.Finder ", 3, ""] });
    expect(settings).toMatchObject({ enabled: true, mark: "frame", color: "#abcdef", width: 12, opacity: 10, dimOthers: 60, blend: 0, roundness: 24, placement: "outside", motion: "glide", ignore: ["com.apple.Finder"] });
    expect(normalise({ color: "red", roundness: "round" })).toMatchObject({ color: "accent", roundness: "auto" });
    expect(normalise("broken")).toEqual(DEFAULT_HIGHLIGHT);
  });

  it("applies each preset and recognises it, keeping the switch and the ignore list", () => {
    const base = { ...DEFAULT_HIGHLIGHT, enabled: true, ignore: ["Slack"] };
    for (const preset of PRESETS) {
      const applied = applyPreset(base, preset.id);
      expect(matchingPreset(applied)).toBe(preset.id);
      expect(applied.enabled).toBe(true);
      expect(applied.ignore).toEqual(["Slack"]);
    }
    expect(applyPreset(base, "spotlight")).toMatchObject({ mark: "frame", width: 1, opacity: 60, dimOthers: 45 });
    expect(applyPreset(base, "corners").color).toBe("desk");
    expect(matchingPreset({ ...base, width: 7 })).toBeNull();
  });

  it("resets to the defaults but stays on", () => {
    expect(resetHighlight({ ...DEFAULT_HIGHLIGHT, enabled: true, width: 9 })).toEqual({ ...DEFAULT_HIGHLIGHT, enabled: true });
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
    expect(radius(DEFAULT_HIGHLIGHT, "macos")).toBe(10);
    expect(radius(DEFAULT_HIGHLIGHT, "windows")).toBe(8);
    expect(radius(DEFAULT_HIGHLIGHT, "linux")).toBe(6);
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
