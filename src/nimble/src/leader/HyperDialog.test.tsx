import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { OpenSettingsContext } from "../app/openSettings";
import { HostContext, type Host } from "../app/platform";
import { ToastProvider } from "../app/toasts";
import { mockCommands } from "../test/mockCommands";
import HyperDialog from "./HyperDialog";
import { newLeader, type HyperConfig, type HyperStatus, type Leader } from "./types";

const off: HyperStatus = {
  supported: true,
  enabled: false,
  key: "capsLock",
  quickPress: "none",
  includeShift: true,
  secureInput: false,
  active: false,
  error: null,
};

function open(
  setHyper: (config: HyperConfig) => HyperStatus,
  { initial = off, nativeInput = true, platform = "macos", leaders = [] }: {
    initial?: HyperStatus; nativeInput?: boolean; platform?: Host["platform"]; leaders?: Leader[];
  } = {},
) {
  const requests: HyperConfig[] = [];
  mockCommands({
    leader_request: ({ request }) => {
      if (request.kind === "setHyper") {
        const { kind: _kind, ...config } = request;
        void _kind;
        requests.push(config);
        return setHyper(config);
      }
      return null;
    },
  });
  const onClose = vi.fn();
  render(
    <HostContext.Provider value={{ platform, wayland: false }}>
      <OpenSettingsContext.Provider value={vi.fn()}>
        <ToastProvider>
          <HyperDialog hyper={initial} nativeInput={nativeInput} leaders={leaders} onClose={onClose} />
        </ToastProvider>
      </OpenSettingsContext.Provider>
    </HostContext.Provider>,
  );
  return { requests, onClose };
}

describe("HyperDialog", () => {
  it("changes nothing when cancelled after selecting a Hyper key", () => {
    const { requests, onClose } = open(() => off);
    const keySelect = screen.getByLabelText("Hyper Key");
    expect(keySelect).toHaveValue("disabled");
    fireEvent.change(keySelect, { target: { value: "capsLock" } });
    expect(keySelect).toHaveValue("capsLock");
    expect(screen.getByLabelText("Quick Press")).toHaveValue("none");
    expect(screen.getByRole("switch", { name: "Include Shift (⇧)" })).toHaveAttribute("aria-checked", "true");
    expect(screen.getByRole("switch", { name: "Secure Input Compatibility" })).toHaveAttribute("aria-checked", "false");
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(onClose).toHaveBeenCalled();
    expect(requests).toEqual([]);
  });

  it("applies key, Quick Press, Include Shift and Secure Input Compatibility on Done and closes", async () => {
    const { requests, onClose } = open((config) => ({ ...off, ...config, active: config.enabled }));
    fireEvent.change(screen.getByLabelText("Hyper Key"), { target: { value: "capsLock" } });
    expect(screen.getByText(/use Hyper \(⌃⌥⇧⌘\)/)).toBeInTheDocument();

    fireEvent.change(screen.getByLabelText("Quick Press"), { target: { value: "escape" } });
    fireEvent.click(screen.getByRole("switch", { name: "Include Shift (⇧)" }));
    expect(screen.getByText(/use Hyper \(⌃⌥⌘\)/)).toBeInTheDocument();

    fireEvent.click(screen.getByRole("switch", { name: "Secure Input Compatibility" }));
    fireEvent.change(screen.getByLabelText("Hyper Key"), { target: { value: "rightOption" } });
    expect(screen.getByText(/when Right Option \(⌥\) is pressed without any other keys/)).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Done" }));
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(requests).toEqual([
      {
        enabled: true,
        key: "rightOption",
        quickPress: "escape",
        includeShift: false,
        secureInput: true,
      },
    ]);
  });

  it("keeps configuration separate from assignments and warns about any competing app", () => {
    open(() => off, { initial: { ...off, enabled: true, active: true } });
    expect(screen.queryByRole("button", { name: "Assign shortcuts" })).not.toBeInTheDocument();
    expect(screen.queryByText(/give each key an action|Your shortcuts appear/)).not.toBeInTheDocument();
    expect(screen.queryByText(/Raycast/)).not.toBeInTheDocument();
    expect(screen.getByText("Only one app should control the Hyper key. Turn off Hyper key control in any other app before enabling it here.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Done" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Cancel" })).toBeInTheDocument();
  });

  it("can disable an active Hyper key", async () => {
    const active: HyperStatus = { ...off, enabled: true, active: true };
    const { requests, onClose } = open((config) => ({ ...off, ...config, active: config.enabled }), { initial: active });
    expect(screen.getByLabelText("Hyper Key")).toHaveValue("capsLock");
    fireEvent.change(screen.getByLabelText("Hyper Key"), { target: { value: "disabled" } });
    expect(screen.queryByLabelText("Quick Press")).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Done" }));
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(requests).toEqual([
      {
        enabled: false,
        key: "capsLock",
        quickPress: "none",
        includeShift: true,
        secureInput: false,
      },
    ]);
  });

  it("does not call the backend on Done when nothing changed", () => {
    const { requests, onClose } = open(() => off);
    fireEvent.click(screen.getByRole("button", { name: "Done" }));
    expect(onClose).toHaveBeenCalled();
    expect(requests).toEqual([]);
  });

  it("shows what setHyper returns at once, and stays open on a refused remap", async () => {
    const refused: HyperStatus = { ...off, enabled: true, error: "macOS did not apply the Hyper key remap." };
    const { onClose } = open(() => refused);
    fireEvent.change(screen.getByLabelText("Hyper Key"), { target: { value: "capsLock" } });
    fireEvent.click(screen.getByRole("button", { name: "Done" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("macOS did not apply the Hyper key remap.");
    expect(screen.getByLabelText("Hyper Key")).toHaveValue("capsLock");
    expect(onClose).not.toHaveBeenCalled();
    // The backend already saved the choice.
    fireEvent.click(screen.getByRole("button", { name: "Done" }));
    expect(onClose).toHaveBeenCalled();
  });

  it("keeps the choice with a permission note when capture is missing", async () => {
    const { onClose } = open((config) => ({ ...off, ...config, active: false }), { nativeInput: false });
    fireEvent.change(screen.getByLabelText("Hyper Key"), { target: { value: "capsLock" } });
    expect(screen.getByRole("button", { name: "Allow Accessibility and Input Monitoring" })).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Done" }));
    await waitFor(() => expect(onClose).toHaveBeenCalled());
  });

  it("shows Windows key names and Office shortcuts only while Shift is included", () => {
    open(() => off, { platform: "windows" });
    expect(screen.getByRole("option", { name: "Right Win" })).toBeInTheDocument();
    expect(screen.getByRole("option", { name: "Left Ctrl" })).toBeInTheDocument();
    fireEvent.change(screen.getByLabelText("Hyper Key"), { target: { value: "rightCommand" } });
    expect(screen.getByText(/Ctrl\+Alt\+Shift\+Win/)).toBeInTheDocument();
    expect(screen.getByText(/Office, including W, T, O, P, D, L, X, Y and N/)).toBeInTheDocument();
    expect(screen.queryByRole("switch", { name: "Secure Input Compatibility" })).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("switch", { name: "Include Shift" }));
    expect(screen.queryByText(/Office, including/)).not.toBeInTheDocument();
    expect(screen.getByText(/Ctrl\+Alt\+Win/)).toBeInTheDocument();
  });

  it("prevents choosing an existing Tap leader as the Hyper key on X11", () => {
    const leader = newLeader("Apps", { key: "AltRight", mode: "tap" });
    open(() => off, { platform: "linux", leaders: [leader] });
    expect(screen.getByRole("option", { name: "Right Super" })).toBeInTheDocument();
    expect(screen.getByRole("option", { name: "Right Alt" })).toBeInTheDocument();
    fireEvent.change(screen.getByLabelText("Hyper Key"), { target: { value: "rightOption" } });
    expect(screen.getByRole("alert")).toHaveTextContent("Apps uses a key Hyper needs.");
    expect(screen.getByRole("button", { name: "Done" })).toBeDisabled();
    fireEvent.change(screen.getByLabelText("Hyper Key"), { target: { value: "capsLock" } });
    expect(screen.getByRole("button", { name: "Done" })).toBeEnabled();
    expect(screen.queryByRole("switch", { name: "Secure Input Compatibility" })).not.toBeInTheDocument();
  });

  it("reports a failed apply and stays open", async () => {
    const { onClose } = open(() => {
      throw new Error("Could not save");
    });
    fireEvent.change(screen.getByLabelText("Hyper Key"), { target: { value: "capsLock" } });
    fireEvent.click(screen.getByRole("button", { name: "Done" }));
    expect(await screen.findByText(/Could not save/)).toBeInTheDocument();
    expect(onClose).not.toHaveBeenCalled();
  });
});
