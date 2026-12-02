import { act, fireEvent, render, screen, within } from "@testing-library/react";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";
import { OpenAppRulesContext } from "../app/openAppRules";
import { HostContext, type Host } from "../app/platform";
import { newShellCommand, type Action, type Target } from "../runtime/types";
import { mockCommands } from "../test/mockCommands";
import type { Displays, Profile, SavedLayout, WorkspaceDisplay } from "./api";
import Arrange, { Canvas } from "./Arrange";

const OFF: Target = { type: "unavailable" };

function app(id: string, label: string, bundle: string): Action {
  return { id, label, targets: { macos: { type: "app", app: { kind: "bundleId", id: bundle } }, windows: OFF, linux: OFF } };
}

const figma = app("figma", "Figma", "com.figma.Desktop");
const slack = app("slack", "Slack", "com.tinyspeck.slackmacgap");
const notes: Action = { id: "notes", label: "Notes", targets: { macos: { type: "folder", path: "~/Notes" }, windows: OFF, linux: OFF } };

const builtIn: WorkspaceDisplay = { id: "d1", name: "Built-in", workArea: { x: 0, y: 0, width: 1512, height: 944 }, primary: true };
const studio: WorkspaceDisplay = { id: "d2", name: "Studio", workArea: { x: 1512, y: 0, width: 2560, height: 1415 }, primary: false };

function connected(list: WorkspaceDisplay[], patch: Partial<Displays> = {}): Displays {
  return { platform: "macos", displays: list, wayland: false, unavailable: null, ...patch };
}

const laptopOnly: SavedLayout = { platform: "macos", displays: ["d1"], displayNames: { d1: "Built-in" }, placements: [] };
const desk: SavedLayout = {
  platform: "macos",
  displays: ["d1", "d2"],
  displayNames: { d1: "Built-in", d2: "Studio" },
  placements: [{ id: "p1", itemId: "figma", title: "", displayId: "d2", rect: { x: 0, y: 0, width: 50, height: 100 } }],
};
const windowsSetup: SavedLayout = { platform: "windows", displays: ["w1"], placements: [] };

function profile(patch: Partial<Profile> = {}): Profile {
  return { id: "work", name: "Client work", items: [figma, slack, notes], ...patch };
}

interface HarnessProps {
  initial: Profile;
  displays: Displays | null;
  host?: Host;
  onChange?: (profile: Profile, options?: { quiet?: boolean }) => void;
}

function Harness({ initial, displays, host = { platform: "macos", wayland: false }, onChange }: HarnessProps) {
  const [current, setCurrent] = useState(initial);
  return (
    <HostContext.Provider value={host}>
      <Arrange
        profile={current}
        displays={displays}
        onChange={(next, options) => {
          setCurrent(next);
          onChange?.(next, options);
        }}
      />
    </HostContext.Provider>
  );
}

function lastProfile(onChange: ReturnType<typeof vi.fn>): Profile {
  return onChange.mock.lastCall?.[0] as Profile;
}

describe("Arrange", () => {
  it("starts with no setups and adds one for the connected displays", () => {
    const onChange = vi.fn();
    render(<Harness initial={profile()} displays={connected([builtIn, studio])} onChange={onChange} />);
    expect(screen.getByText(/No display setups yet/)).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Use connected displays" }));
    expect(lastProfile(onChange).layouts).toEqual([
      { platform: "macos", displays: ["d1", "d2"], displayNames: { d1: "Built-in", d2: "Studio" }, placements: [] },
    ]);
    const tab = screen.getByRole("tab", { name: /Built-in \+ Studio/ });
    expect(tab).toHaveAttribute("aria-selected", "true");
    expect(tab).toHaveTextContent("connected now");
    expect(screen.getByRole("button", { name: "Remove the Built-in + Studio setup" })).toBeInTheDocument();
  });

  it("selects the matching setup instead of adding a second one", () => {
    const onChange = vi.fn();
    render(<Harness initial={profile({ layouts: [desk, laptopOnly] })} displays={connected([builtIn])} onChange={onChange} />);
    // The connected setup opens first.
    expect(screen.getByRole("tab", { name: /^Built-in(?! \+)/ })).toHaveAttribute("aria-selected", "true");
    const deskTab = screen.getByRole("tab", { name: /Built-in \+ Studio/ });
    expect(deskTab).toHaveTextContent("2 displays");

    fireEvent.click(deskTab);
    expect(deskTab).toHaveAttribute("aria-selected", "true");
    fireEvent.click(screen.getByRole("button", { name: "Use connected displays" }));
    expect(screen.getByRole("tab", { name: /^Built-in(?! \+)/ })).toHaveAttribute("aria-selected", "true");
    expect(onChange).not.toHaveBeenCalled();
  });

  it("cannot use connected displays before they are known, and shows why displays are unavailable", () => {
    const { unmount } = render(<Harness initial={profile()} displays={null} />);
    expect(screen.getByRole("button", { name: "Use connected displays" })).toBeDisabled();
    unmount();
    render(<Harness initial={profile()} displays={connected([], { unavailable: "Allow Accessibility to see your displays." })} />);
    expect(screen.getByRole("button", { name: "Use connected displays" })).toBeDisabled();
    expect(screen.getByText("Allow Accessibility to see your displays.")).toBeInTheDocument();
  });

  it("only shows this platform's setups", () => {
    render(<Harness initial={profile({ layouts: [windowsSetup] })} displays={connected([builtIn])} />);
    expect(screen.queryAllByRole("tab")).toHaveLength(0);
    expect(screen.getByText(/No display setups yet/)).toBeInTheDocument();
  });

  it("places an app and snaps it to a preset", () => {
    const onChange = vi.fn();
    render(<Harness initial={profile({ layouts: [laptopOnly] })} displays={connected([builtIn])} onChange={onChange} />);
    const presets = within(screen.getByRole("group", { name: "Where the window goes" }));
    expect(presets.getByRole("button", { name: "Right half" })).toBeDisabled();
    expect(screen.getByText("Pick an app first.")).toBeInTheDocument();
    // Only apps can be placed.
    expect(screen.queryByRole("button", { name: /Notes/ })).not.toBeInTheDocument();
    const slackButton = screen.getByRole("button", { name: /Slack/ });
    expect(slackButton).toHaveTextContent("not placed");

    fireEvent.click(slackButton);
    const placed = lastProfile(onChange).layouts?.[0].placements ?? [];
    expect(placed).toHaveLength(1);
    expect(placed[0]).toMatchObject({ itemId: "slack", title: "", displayId: "d1", rect: { x: 0, y: 0, width: 50, height: 100 } });
    expect(onChange.mock.lastCall?.[1]).toEqual({ quiet: false });
    expect(slackButton).toHaveAttribute("aria-pressed", "true");
    expect(slackButton).toHaveTextContent("Built-in");
    expect(presets.getByRole("button", { name: "Left half" })).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByText("Click a display to move the window there.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Slack window" })).toHaveAttribute("aria-pressed", "true");

    fireEvent.click(presets.getByRole("button", { name: "Bottom-right quarter" }));
    expect(lastProfile(onChange).layouts?.[0].placements[0].rect).toEqual({ x: 50, y: 50, width: 50, height: 50 });
    expect(presets.getByRole("button", { name: "Bottom-right quarter" })).toHaveAttribute("aria-pressed", "true");
    expect(presets.getByRole("button", { name: "Left half" })).toHaveAttribute("aria-pressed", "false");
  });

  it("selects an app that is already placed, and moves its window to another display", () => {
    const onChange = vi.fn();
    render(<Harness initial={profile({ layouts: [desk] })} displays={connected([builtIn, studio])} onChange={onChange} />);
    const figmaButton = screen.getByRole("button", { name: /^Figma(?! window)/ });
    expect(figmaButton).toHaveTextContent("Studio");
    expect(screen.getByRole("button", { name: "Figma window" })).toHaveAttribute("aria-pressed", "false");

    // A display click does nothing before a window is picked.
    fireEvent.click(screen.getByRole("button", { name: "Move the window to Built-in" }));
    expect(onChange).not.toHaveBeenCalled();

    fireEvent.click(figmaButton);
    expect(onChange).not.toHaveBeenCalled();
    expect(figmaButton).toHaveAttribute("aria-pressed", "true");

    fireEvent.click(screen.getByRole("button", { name: "Move the window to Built-in" }));
    expect(lastProfile(onChange).layouts?.[0].placements[0].displayId).toBe("d1");
    expect(figmaButton).toHaveTextContent("Built-in");
  });

  it("selects a window by clicking it on the canvas", () => {
    render(<Harness initial={profile({ layouts: [desk] })} displays={connected([builtIn, studio])} />);
    fireEvent.click(screen.getByRole("button", { name: "Figma window" }));
    expect(screen.getByRole("button", { name: "Figma window" })).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByText("Exact position for Figma")).toBeInTheDocument();
  });

  it("edits the exact position and title quietly, keeping the window on screen", () => {
    const onChange = vi.fn();
    render(<Harness initial={profile({ layouts: [desk] })} displays={connected([builtIn, studio])} onChange={onChange} />);
    fireEvent.click(screen.getByRole("button", { name: /^Figma(?! window)/ }));
    fireEvent.click(screen.getByText("Exact position for Figma"));

    fireEvent.change(screen.getByLabelText("Left %"), { target: { value: "70" } });
    expect(lastProfile(onChange).layouts?.[0].placements[0].rect).toEqual({ x: 70, y: 0, width: 30, height: 100 });
    expect(onChange.mock.lastCall?.[1]).toEqual({ quiet: true });

    fireEvent.change(screen.getByLabelText("Top %"), { target: { value: "20" } });
    fireEvent.change(screen.getByLabelText("Height %"), { target: { value: "50" } });
    fireEvent.change(screen.getByLabelText("Width %"), { target: { value: "25" } });
    expect(lastProfile(onChange).layouts?.[0].placements[0].rect).toEqual({ x: 70, y: 20, width: 25, height: 50 });
    expect(screen.getByLabelText("Width %")).toHaveValue(25);

    fireEvent.change(screen.getByLabelText("Window title (optional)"), { target: { value: "Design system" } });
    expect(lastProfile(onChange).layouts?.[0].placements[0].title).toBe("Design system");
    expect(onChange.mock.lastCall?.[1]).toEqual({ quiet: true });
  });

  it("removes a window from the layout", () => {
    const onChange = vi.fn();
    render(<Harness initial={profile({ layouts: [desk] })} displays={connected([builtIn, studio])} onChange={onChange} />);
    fireEvent.click(screen.getByRole("button", { name: /^Figma(?! window)/ }));
    fireEvent.click(screen.getByRole("button", { name: "Remove from this layout" }));
    expect(lastProfile(onChange).layouts?.[0].placements).toEqual([]);
    expect(screen.queryByText(/Exact position/)).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: /^Figma(?! window)/ })).toHaveTextContent("not placed");
  });

  it("removes a setup", () => {
    const onChange = vi.fn();
    render(<Harness initial={profile({ layouts: [windowsSetup, laptopOnly, desk] })} displays={connected([builtIn, studio])} onChange={onChange} />);
    expect(screen.getByRole("tab", { name: /Built-in \+ Studio/ })).toHaveAttribute("aria-selected", "true");
    fireEvent.click(screen.getByRole("button", { name: "Remove the Built-in + Studio setup" }));
    expect(lastProfile(onChange).layouts).toEqual([windowsSetup, laptopOnly]);
    expect(screen.getAllByRole("tab")).toHaveLength(1);
    expect(screen.getByRole("tab", { name: /Built-in/ })).toHaveAttribute("aria-selected", "true");

    fireEvent.click(screen.getByRole("button", { name: "Remove the Built-in setup" }));
    expect(lastProfile(onChange).layouts).toEqual([windowsSetup]);
    expect(screen.getByText(/No display setups yet/)).toBeInTheDocument();
  });

  it("says to add an app when there is nothing to place", () => {
    render(<Harness initial={profile({ items: [notes], layouts: [laptopOnly] })} displays={connected([builtIn])} />);
    expect(screen.getByText("Add an app to place its window.")).toBeInTheDocument();
  });

  it("names a disconnected setup by its saved names and IDs", () => {
    const away: SavedLayout = { platform: "macos", displays: ["d9", "d8"], displayNames: { d9: "Projector" }, placements: [] };
    render(<Harness initial={profile({ layouts: [away] })} displays={connected([builtIn])} />);
    expect(screen.getByRole("tab", { name: /Projector \+ d8/ })).toHaveTextContent("2 displays");
    expect(screen.getByText("Projector")).toBeInTheDocument();
  });

  it("asks for a Wayland command instead of a layout", async () => {
    const calls = mockCommands({ runtime_request: () => false });
    const onChange = vi.fn();
    render(<Harness initial={profile({ layouts: [laptopOnly] })} displays={null} host={{ platform: "linux", wayland: true }} onChange={onChange} />);
    expect(screen.getByText(/Wayland doesn't let apps move other apps' windows/)).toBeInTheDocument();
    expect(screen.queryByRole("tablist")).not.toBeInTheDocument();
    await act(async () => {});

    fireEvent.change(screen.getByLabelText("Command"), { target: { value: "swaymsg 'workspace 2'" } });
    expect(onChange).toHaveBeenLastCalledWith({ ...profile({ layouts: [laptopOnly] }), waylandCommand: newShellCommand("swaymsg 'workspace 2'") }, { quiet: true });

    fireEvent.change(screen.getByLabelText("Command"), { target: { value: "  " } });
    expect(lastProfile(onChange).waylandCommand).toBeNull();
    expect(calls).toEqual([]);
  });

  it("keeps a Wayland command in program and arguments form", async () => {
    mockCommands({ runtime_request: () => false });
    const onChange = vi.fn();
    const argv = { mode: "argv" as const, program: "hyprctl", args: [], cwd: null, env: [], timeoutMs: 60000, maxOutputBytes: 65536 };
    render(<Harness initial={profile({ waylandCommand: argv })} displays={null} host={{ platform: "linux", wayland: true }} onChange={onChange} />);
    await act(async () => {});
    fireEvent.change(screen.getByLabelText("Program"), { target: { value: "" } });
    expect(lastProfile(onChange).waylandCommand).toEqual({ ...argv, program: "" });
  });

  it("arranges windows on Linux under X11", () => {
    const x11: SavedLayout = { platform: "linux", displays: ["x1"], displayNames: { x1: "eDP-1" }, placements: [] };
    render(<Harness initial={profile({ layouts: [x11] })} displays={connected([], { platform: "linux" })} host={{ platform: "linux", wayland: false }} />);
    expect(screen.getByRole("tab", { name: /eDP-1/ })).toBeInTheDocument();
    expect(screen.getByText("Add an app to place its window.")).toBeInTheDocument();
  });

  it("warns about excluded apps on the Arrange canvas while preserving their saved placements", async () => {
    mockCommands({
      workspace_request: ({ request }) => {
        if (request.kind !== "excludedApps") throw new Error(`Unexpected ${request.kind}`);
        return request.apps.map((app) => app.kind === "bundleId" && ["com.figma.Desktop", "com.tinyspeck.slackmacgap"].includes(app.id));
      },
    });
    const onChange = vi.fn();
    const { container } = render(
      <Harness
        initial={profile({ layouts: [desk] })}
        displays={connected([builtIn, studio])}
        onChange={onChange}
      />,
    );
    expect(await screen.findByRole("status")).toHaveTextContent("Figma is excluded. Nimble opens it but won't place it here. Its saved spot is kept.");
    const figmaRect = screen.getByRole("button", { name: "Figma window, Excluded · not positioned" });
    expect(figmaRect).toHaveClass("wrect", "ex");
    // Unplaced excluded app cannot have a new placement created.
    expect(screen.getByRole("button", { name: /Slack/ })).toBeDisabled();
    // Selecting the excluded placement keeps presets disabled and preserves its stored rect.
    fireEvent.click(figmaRect);
    expect(screen.getByRole("button", { name: "Right half" })).toBeDisabled();
    expect(screen.getByText("Excluded · not positioned. Its saved spot is kept.")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Move the window to Built-in" }));
    expect(onChange).not.toHaveBeenCalled();
    expect(container.querySelectorAll(".wrect.ex")).toHaveLength(1);
    // Without a way to open App rules, the warning offers no link.
    expect(screen.queryByRole("button", { name: "Open App rules" })).not.toBeInTheDocument();
  });

  it("links an excluded app's warning to App rules", async () => {
    mockCommands({
      workspace_request: ({ request }) => {
        if (request.kind !== "excludedApps") throw new Error(`Unexpected ${request.kind}`);
        return request.apps.map((app) => app.kind === "bundleId" && app.id === "com.figma.Desktop");
      },
    });
    const open = vi.fn();
    render(
      <OpenAppRulesContext.Provider value={open}>
        <Harness initial={profile({ layouts: [desk] })} displays={connected([builtIn, studio])} onChange={vi.fn()} />
      </OpenAppRulesContext.Provider>,
    );
    fireEvent.click(await screen.findByRole("button", { name: "Open App rules" }));
    expect(open).toHaveBeenCalledOnce();
  });
});

describe("Canvas", () => {
  it("draws a small preview without controls", () => {
    const { container } = render(<Canvas profile={profile()} layout={desk} live={connected([builtIn, studio])} platform="macos" mini />);
    expect(container.querySelector(".canvas.mini")).toHaveAttribute("aria-hidden", "true");
    expect(container.querySelectorAll(".disp")).toHaveLength(2);
    expect(container.querySelectorAll("span.wrect")).toHaveLength(1);
    expect(screen.queryByRole("button")).not.toBeInTheDocument();
  });

  it("draws displays from another platform as away, and skips windows of removed items", () => {
    const layout: SavedLayout = { ...desk, placements: [...desk.placements, { id: "p2", itemId: "gone", title: "", displayId: "d1", rect: { x: 0, y: 0, width: 10, height: 10 } }] };
    const { container } = render(<Canvas profile={profile()} layout={layout} live={connected([builtIn], { platform: "windows" })} platform="macos" />);
    expect(screen.getByLabelText("Display layout")).toBeInTheDocument();
    expect(container.querySelectorAll(".disp.away")).toHaveLength(2);
    expect(container.querySelectorAll(".wrect")).toHaveLength(1);
  });
});
