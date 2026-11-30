import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { OpenSettingsContext } from "../app/openSettings";
import { HostContext } from "../app/platform";
import { ToastProvider } from "../app/toasts";
import { mockCommands } from "../test/mockCommands";
import HyperDialog from "./HyperDialog";
import type { HyperStatus } from "./types";

const off: HyperStatus = { supported: true, enabled: false, active: false, error: null };

function open(setHyper: (enabled: boolean) => HyperStatus, nativeInput = true) {
  const requests: boolean[] = [];
  mockCommands({
    leader_request: ({ request }) => {
      if (request.kind === "setHyper") {
        requests.push(request.enabled);
        return setHyper(request.enabled);
      }
      return null;
    },
  });
  const onClose = vi.fn();
  render(
    <HostContext.Provider value={{ platform: "macos", wayland: false }}>
      <OpenSettingsContext.Provider value={vi.fn()}>
        <ToastProvider>
          <HyperDialog hyper={off} nativeInput={nativeInput} onClose={onClose} />
        </ToastProvider>
      </OpenSettingsContext.Provider>
    </HostContext.Provider>,
  );
  return { requests, onClose };
}

describe("HyperDialog", () => {
  it("changes nothing when cancelled after moving the switch", () => {
    const { requests, onClose } = open(() => off);
    const toggle = screen.getByRole("switch", { name: "Caps Lock as Hyper on this Mac" });
    fireEvent.click(toggle);
    expect(toggle).toHaveAttribute("aria-checked", "true");
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(onClose).toHaveBeenCalled();
    expect(requests).toEqual([]);
  });

  it("applies the switch on Done and closes", async () => {
    const { requests, onClose } = open((enabled) => ({ ...off, enabled, active: enabled }));
    fireEvent.click(screen.getByRole("switch"));
    fireEvent.click(screen.getByRole("button", { name: "Done" }));
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(requests).toEqual([true]);
  });

  it("does not call the backend on Done when the switch did not move", () => {
    const { requests, onClose } = open(() => off);
    fireEvent.click(screen.getByRole("button", { name: "Done" }));
    expect(onClose).toHaveBeenCalled();
    expect(requests).toEqual([]);
  });

  it("shows what setHyper returns at once, and stays open on a refused remap", async () => {
    const refused = { ...off, enabled: true, error: "macOS refused to remap Caps Lock." };
    const { onClose } = open(() => refused);
    fireEvent.click(screen.getByRole("switch"));
    fireEvent.click(screen.getByRole("button", { name: "Done" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("macOS refused to remap Caps Lock.");
    // The page's status prop is unchanged, yet the switch reads on.
    expect(screen.getByRole("switch")).toHaveAttribute("aria-checked", "true");
    expect(onClose).not.toHaveBeenCalled();
    // The backend already saved the choice.
    fireEvent.click(screen.getByRole("button", { name: "Done" }));
    expect(onClose).toHaveBeenCalled();
  });

  it("keeps the switch on with a permission note when capture is missing", async () => {
    const { onClose } = open((enabled) => ({ ...off, enabled }), false);
    fireEvent.click(screen.getByRole("switch"));
    expect(screen.getByRole("button", { name: "Allow Accessibility and Input Monitoring" })).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Done" }));
    await waitFor(() => expect(onClose).toHaveBeenCalled());
  });

  it("reports a failed apply and stays open", async () => {
    const { onClose } = open(() => {
      throw new Error("Could not save");
    });
    fireEvent.click(screen.getByRole("switch"));
    fireEvent.click(screen.getByRole("button", { name: "Done" }));
    expect(await screen.findByText(/Could not save/)).toBeInTheDocument();
    expect(onClose).not.toHaveBeenCalled();
  });
});
