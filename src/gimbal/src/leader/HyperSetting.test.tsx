import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { OpenSettingsContext } from "../app/openSettings";
import type { Platform } from "../runtime/types";
import { mockCommands } from "../test/mockCommands";
import HyperSetting from "./HyperSetting";
import type { HyperStatus, Trigger } from "./types";

const off: HyperStatus = { supported: true, enabled: false, active: false, error: null };
const tab: Trigger = { key: "Tab", mode: "tap", holdMs: 300 };
const caps: Trigger = { key: "CapsLock", mode: "tap", holdMs: 300 };

function show({ platform = "macos", hyper = off, trigger = tab, nativeError = null, setHyper = (enabled: boolean): HyperStatus => ({ ...off, enabled, active: enabled }) }: {
  platform?: Platform;
  hyper?: HyperStatus | undefined;
  trigger?: Trigger;
  nativeError?: string | null;
  setHyper?: (enabled: boolean) => HyperStatus;
} = {}) {
  const calls = mockCommands({
    leader_request: ({ request }) => {
      if (request.kind === "setHyper") return setHyper(request.enabled);
      throw new Error(`Unexpected ${request.kind}`);
    },
  });
  const onUse = vi.fn();
  const openSettings = vi.fn();
  const view = render(
    <OpenSettingsContext.Provider value={openSettings}>
      <HyperSetting platform={platform} hyper={hyper} trigger={trigger} nativeError={nativeError} onUse={onUse} />
    </OpenSettingsContext.Provider>,
  );
  return { calls, onUse, openSettings, ...view };
}

describe("HyperSetting", () => {
  it("is off until turned on, and asks the backend to remap Caps Lock", async () => {
    const { calls } = show();
    const toggle = screen.getByRole("switch", { name: "Caps Lock as Hyper on this Mac" });
    expect(toggle).toHaveAttribute("aria-checked", "false");
    expect(screen.queryByText(/Raycast/)).not.toBeInTheDocument();
    fireEvent.click(toggle);
    await waitFor(() => expect(calls.some((call) => JSON.stringify(call.payload).includes('"setHyper"'))).toBe(true));
    expect(JSON.stringify(calls.at(-1)?.payload)).toContain('"enabled":true');
  });

  it("explains Raycast and offers Caps Lock for this leader once on", () => {
    const { onUse } = show({ hyper: { ...off, enabled: true, active: true } });
    expect(screen.getByText(/turn that off in Raycast's settings first/)).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Open this leader with Caps Lock" }));
    expect(onUse).toHaveBeenCalled();
  });

  it("sends a missing permission to Settings and shows a remap failure", () => {
    const { openSettings } = show({ hyper: { ...off, enabled: true }, nativeError: "No access" });
    fireEvent.click(screen.getByRole("button", { name: "Allow Accessibility and Input Monitoring" }));
    expect(openSettings).toHaveBeenCalledWith("permissions");

    show({ hyper: { ...off, enabled: true, error: "macOS refused to remap Caps Lock." } });
    expect(screen.getByRole("alert")).toHaveTextContent("macOS refused to remap Caps Lock.");
  });

  it("reports a failed toggle", async () => {
    show({ setHyper: () => { throw new Error("Could not save"); } });
    fireEvent.click(screen.getByRole("switch"));
    expect(await screen.findByRole("alert")).toHaveTextContent("Could not save");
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
