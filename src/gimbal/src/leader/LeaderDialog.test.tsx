import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { OpenSettingsContext } from "../app/openSettings";
import { HostContext } from "../app/platform";
import { ToastProvider } from "../app/toasts";
import type { Permissions } from "../runtime/types";
import { mockCommands } from "../test/mockCommands";
import LeaderDialog from "./LeaderDialog";
import type { HyperStatus, Leader, LeaderStatus } from "./types";

const main: Leader = { id: "main", name: "Main", trigger: { key: "Tab", mode: "tap", holdMs: 300 }, helpMode: "delayed", helpDelayMs: 2000, items: [] };
const off: HyperStatus = { supported: true, enabled: false, active: false, error: null };
const status = (hyper: HyperStatus, nativeInput = true): LeaderStatus => ({ error: null, suggestions: [], nativeInput, portal: { state: "notUsed" }, hyper });
const allowed: Permissions = { accessibility: "allowed", inputMonitoring: "allowed" };

function open(leaderStatus: LeaderStatus, setHyper: (enabled: boolean) => HyperStatus, leader: Leader = main) {
  const requests: boolean[] = [];
  mockCommands({
    runtime_request: () => allowed,
    leader_request: ({ request }) => {
      if (request.kind === "setHyper") {
        requests.push(request.enabled);
        return setHyper(request.enabled);
      }
      return null;
    },
  });
  const onConfirm = vi.fn();
  const onClose = vi.fn();
  render(
    <HostContext.Provider value={{ platform: "macos", wayland: false }}>
      <OpenSettingsContext.Provider value={vi.fn()}>
        <ToastProvider>
          <LeaderDialog mode="edit" leader={leader} leaders={[leader]} status={leaderStatus} savedLeader={leader} onConfirm={onConfirm} onRemove={vi.fn()} onClose={onClose} />
        </ToastProvider>
      </OpenSettingsContext.Provider>
    </HostContext.Provider>,
  );
  return { requests, onConfirm, onClose };
}

describe("LeaderDialog and Caps Lock as Hyper", () => {
  it("changes nothing when cancelled after moving the switch", () => {
    const { requests, onClose, onConfirm } = open(status(off), () => off);
    const toggle = screen.getByRole("switch", { name: "Caps Lock as Hyper on this Mac" });
    fireEvent.click(toggle);
    expect(toggle).toHaveAttribute("aria-checked", "true");
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(onClose).toHaveBeenCalled();
    expect(onConfirm).not.toHaveBeenCalled();
    expect(requests).toEqual([]);
  });

  it("applies the switch on Done and closes", async () => {
    const { requests, onConfirm } = open(status(off), (enabled) => ({ ...off, enabled, active: enabled }));
    fireEvent.click(screen.getByRole("switch"));
    fireEvent.click(screen.getByRole("button", { name: "Done" }));
    await waitFor(() => expect(onConfirm).toHaveBeenCalledWith(main));
    expect(requests).toEqual([true]);
  });

  it("does not call the backend on Done when the switch did not move", () => {
    const { requests, onConfirm } = open(status(off), () => off);
    fireEvent.click(screen.getByRole("button", { name: "Done" }));
    expect(onConfirm).toHaveBeenCalledWith(main);
    expect(requests).toEqual([]);
  });

  it("shows what setHyper returns at once, and stays open on a refused remap", async () => {
    const refused = { ...off, enabled: true, error: "macOS refused to remap Caps Lock." };
    const { onConfirm } = open(status(off), () => refused);
    fireEvent.click(screen.getByRole("switch"));
    fireEvent.click(screen.getByRole("button", { name: "Done" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("macOS refused to remap Caps Lock.");
    // The page's status prop is unchanged, yet the switch reads on.
    expect(screen.getByRole("switch")).toHaveAttribute("aria-checked", "true");
    expect(onConfirm).not.toHaveBeenCalled();
    // A second Done keeps the leader's changes; the choice is already saved.
    fireEvent.click(screen.getByRole("button", { name: "Done" }));
    expect(onConfirm).toHaveBeenCalledWith(main);
  });

  it("keeps the switch on with a permission note when capture is missing", async () => {
    const shortcut: Leader = { ...main, trigger: { key: "Control+Alt+Space", mode: "shortcut", holdMs: 300 } };
    const { onConfirm } = open(status(off, false), (enabled) => ({ ...off, enabled }), shortcut);
    fireEvent.click(screen.getByRole("switch"));
    expect(screen.getByRole("button", { name: "Allow Accessibility and Input Monitoring" })).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Done" }));
    await waitFor(() => expect(onConfirm).toHaveBeenCalled());
  });

  it("says once why capture is off for a Tap leader", () => {
    open(status(off, false), () => off);
    fireEvent.click(screen.getByRole("switch"));
    expect(screen.queryByText(/Caps Lock stays as it is until Gimbal can watch keys/)).not.toBeInTheDocument();
  });

  it("reports a failed apply and stays open", async () => {
    const { onConfirm } = open(status(off), () => {
      throw new Error("Could not save");
    });
    fireEvent.click(screen.getByRole("switch"));
    fireEvent.click(screen.getByRole("button", { name: "Done" }));
    expect(await screen.findByText(/Could not save/)).toBeInTheDocument();
    expect(onConfirm).not.toHaveBeenCalled();
  });
});
