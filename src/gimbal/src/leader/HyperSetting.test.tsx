import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { OpenSettingsContext } from "../app/openSettings";
import type { Platform } from "../runtime/types";
import HyperSetting from "./HyperSetting";
import type { HyperStatus, Trigger } from "./types";

const off: HyperStatus = { supported: true, enabled: false, active: false, error: null };
const tab: Trigger = { key: "Tab", mode: "tap", holdMs: 300 };
const caps: Trigger = { key: "CapsLock", mode: "tap", holdMs: 300 };

function show({ platform = "macos", hyper = off, enabled = hyper?.enabled ?? false, error = null, trigger = tab, nativeError = null }: {
  platform?: Platform;
  hyper?: HyperStatus | undefined;
  enabled?: boolean;
  error?: string | null;
  trigger?: Trigger;
  nativeError?: string | null;
} = {}) {
  const onUse = vi.fn();
  const onToggle = vi.fn();
  const openSettings = vi.fn();
  const view = render(
    <OpenSettingsContext.Provider value={openSettings}>
      <HyperSetting platform={platform} hyper={hyper} enabled={enabled} onToggle={onToggle} error={error} trigger={trigger} nativeError={nativeError} onUse={onUse} />
    </OpenSettingsContext.Provider>,
  );
  return { onUse, onToggle, openSettings, ...view };
}

describe("HyperSetting", () => {
  it("shows the switch as held and reports a toggle without applying it", () => {
    const { onToggle } = show();
    const toggle = screen.getByRole("switch", { name: "Caps Lock as Hyper on this Mac" });
    expect(toggle).toHaveAttribute("aria-checked", "false");
    expect(screen.queryByText(/Raycast/)).not.toBeInTheDocument();
    fireEvent.click(toggle);
    expect(onToggle).toHaveBeenCalledWith(true);
  });

  it("explains Raycast and offers Caps Lock for this leader once on", () => {
    const { onUse } = show({ enabled: true });
    expect(screen.getByRole("switch")).toHaveAttribute("aria-checked", "true");
    expect(screen.getByText(/turn that off in Raycast's settings first/)).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Open this leader with Caps Lock" }));
    expect(onUse).toHaveBeenCalled();
  });

  it("sends a missing permission to Settings as soon as the switch is on", () => {
    const { openSettings } = show({ enabled: true, nativeError: "No access" });
    fireEvent.click(screen.getByRole("button", { name: "Allow Accessibility and Input Monitoring" }));
    expect(openSettings).toHaveBeenCalledWith("permissions");
  });

  it("shows a remap failure for the saved choice or a failed apply", () => {
    const { unmount } = show({ hyper: { ...off, enabled: true, error: "macOS refused to remap Caps Lock." } });
    expect(screen.getByRole("alert")).toHaveTextContent("macOS refused to remap Caps Lock.");
    unmount();
    // Moving the switch hides the saved choice's error.
    show({ hyper: { ...off, enabled: true, error: "macOS refused to remap Caps Lock." }, enabled: false });
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    show({ error: "Could not save" });
    expect(screen.getByRole("alert")).toHaveTextContent("Could not save");
  });

  it("asks to turn Hyper on for a Caps Lock leader", () => {
    show({ trigger: caps });
    expect(screen.getByText("Turn on Caps Lock as Hyper to open this leader with Caps Lock.")).toBeInTheDocument();
  });

  it("keeps a Caps Lock leader inactive on other desktops", () => {
    const { container } = show({ platform: "windows", hyper: { ...off, supported: false } });
    expect(container).toBeEmptyDOMElement();
    show({ platform: "linux", hyper: undefined, trigger: caps });
    expect(screen.getByText(/kept but does nothing here/)).toBeInTheDocument();
  });
});
