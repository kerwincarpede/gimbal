import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { HostContext } from "../app/platform";
import { mockCommands } from "../test/mockCommands";
import type { LeaderRequest } from "./api";
import MenuSettingsSection from "./MenuSettingsSection";
import { DEFAULT_MENU_SETTINGS, type MenuSettings } from "./menuSettings";

function section({ wayland = false, saved = DEFAULT_MENU_SETTINGS, refuse = false }: { wayland?: boolean; saved?: MenuSettings; refuse?: boolean } = {}) {
  const calls = mockCommands({
    leader_request: ({ request }) => {
      if (request.kind === "menuSettings") return saved;
      if (request.kind === "setMenuSettings") {
        if (refuse) throw "Could not save the menu settings.";
        // The backend brings values into range.
        return { ...request.settings, roundness: Math.min(request.settings.roundness, 28) };
      }
      throw new Error(`Unexpected ${request.kind}`);
    },
  });
  render(
    <HostContext.Provider value={{ platform: "macos", wayland }}>
      <MenuSettingsSection />
    </HostContext.Provider>,
  );
  const saves = () =>
    calls
      .map(({ payload }) => (payload as { request?: LeaderRequest } | undefined)?.request)
      .filter((request): request is Extract<LeaderRequest, { kind: "setMenuSettings" }> => request?.kind === "setMenuSettings")
      .map((request) => request.settings);
  return { saves };
}

describe("Settings › Leader menu", () => {
  it("opens in the centre of the pointer's screen until changed", async () => {
    section();
    const place = await screen.findByRole("radiogroup", { name: "Where the menu opens" });
    expect(within(place).getAllByRole("radio")).toHaveLength(10);
    expect(within(place).getByRole("radio", { name: "Centre" })).toHaveAttribute("aria-checked", "true");
    expect(within(screen.getByRole("radiogroup", { name: "Screen" })).getByRole("radio", { name: "Pointer's screen" })).toHaveAttribute("aria-checked", "true");
    expect(within(screen.getByRole("radiogroup", { name: "Motion" })).getByRole("radio", { name: "Lively" })).toHaveAttribute("aria-checked", "true");
    expect(screen.getByRole("slider", { name: "See-through" })).toHaveValue("30");
    expect(screen.getByRole("slider", { name: "Roundness" })).toHaveValue("16");
  });

  it("saves each change on this computer", async () => {
    const { saves } = section();
    fireEvent.click(await screen.findByRole("radio", { name: "Top right" }));
    await waitFor(() => expect(saves()).toHaveLength(1));
    expect(saves()[0]).toEqual({ ...DEFAULT_MENU_SETTINGS, place: "topRight" });
    expect(screen.getByRole("radio", { name: "Top right" })).toHaveAttribute("aria-checked", "true");

    fireEvent.click(screen.getByRole("radio", { name: "At the pointer" }));
    expect(screen.getByText("Centred on the pointer, kept on its screen.")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("radio", { name: "Main screen" }));
    fireEvent.change(screen.getByRole("slider", { name: "See-through" }), { target: { value: "55" } });
    fireEvent.change(screen.getByRole("slider", { name: "Roundness" }), { target: { value: "4" } });
    fireEvent.click(screen.getByRole("radio", { name: "Off" }));
    await waitFor(() => expect(saves()).toHaveLength(6));
    expect(saves()[5]).toEqual({ place: "pointer", screen: "main", seeThrough: 55, roundness: 4, motion: "off" });
    expect(screen.getByText("55%")).toBeInTheDocument();
    expect(screen.getByText("The menu appears at once.")).toBeInTheDocument();
  });

  it("hides place and screen on Wayland, with a note", async () => {
    section({ wayland: true });
    expect(await screen.findByText(/Your desktop decides where the menu opens/)).toBeInTheDocument();
    expect(screen.queryByRole("radiogroup", { name: "Where the menu opens" })).not.toBeInTheDocument();
    expect(screen.queryByRole("radiogroup", { name: "Screen" })).not.toBeInTheDocument();
    expect(screen.getByRole("slider", { name: "Roundness" })).toBeInTheDocument();
  });

  it("says when Lively plays as Calm for less motion", async () => {
    vi.stubGlobal("matchMedia", (query: string) => ({ matches: query.includes("reduce"), media: query }));
    try {
      section();
      expect(await screen.findByText("Your system asks for less motion, so the menu moves as Calm.")).toBeInTheDocument();
    } finally {
      vi.unstubAllGlobals();
    }
  });

  it("shows why a change could not be saved", async () => {
    section({ refuse: true });
    fireEvent.click(await screen.findByRole("radio", { name: "Calm" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Could not save the menu settings.");
  });
});
