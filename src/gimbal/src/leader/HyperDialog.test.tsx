import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { OpenSettingsContext } from "../app/openSettings";
import { HostContext } from "../app/platform";
import { ToastProvider } from "../app/toasts";
import { mockCommands } from "../test/mockCommands";
import HyperDialog from "./HyperDialog";
import type { HyperConfig, HyperStatus } from "./types";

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
  { initial = off, nativeInput = true }: { initial?: HyperStatus; nativeInput?: boolean } = {},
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
  const onShortcuts = vi.fn();
  render(
    <HostContext.Provider value={{ platform: "macos", wayland: false }}>
      <OpenSettingsContext.Provider value={vi.fn()}>
        <ToastProvider>
          <HyperDialog hyper={initial} nativeInput={nativeInput} onClose={onClose} onShortcuts={onShortcuts} />
        </ToastProvider>
      </OpenSettingsContext.Provider>
    </HostContext.Provider>,
  );
  return { requests, onClose, onShortcuts };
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

  it("applies changes before opening shortcut assignments", async () => {
    const { requests, onClose, onShortcuts } = open((config) => ({ ...off, ...config, active: true }));
    expect(screen.queryByRole("button", { name: "Assign shortcuts" })).not.toBeInTheDocument();
    fireEvent.change(screen.getByLabelText("Hyper Key"), { target: { value: "capsLock" } });
    fireEvent.click(screen.getByRole("button", { name: "Assign shortcuts" }));
    await waitFor(() => expect(onShortcuts).toHaveBeenCalledOnce());
    expect(requests[0]).toMatchObject({ enabled: true });
    expect(onClose).not.toHaveBeenCalled();
  });

  it("opens shortcut assignments without saving unchanged settings", () => {
    const { requests, onShortcuts } = open(() => off, { initial: { ...off, enabled: true, active: true } });
    fireEvent.click(screen.getByRole("button", { name: "Assign shortcuts" }));
    expect(onShortcuts).toHaveBeenCalledOnce();
    expect(requests).toEqual([]);
  });

  it("does not open assignments if applying the remap fails", async () => {
    const { onShortcuts } = open(() => ({ ...off, enabled: true, error: "Remap refused" }));
    fireEvent.change(screen.getByLabelText("Hyper Key"), { target: { value: "capsLock" } });
    fireEvent.click(screen.getByRole("button", { name: "Assign shortcuts" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Remap refused");
    expect(onShortcuts).not.toHaveBeenCalled();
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
