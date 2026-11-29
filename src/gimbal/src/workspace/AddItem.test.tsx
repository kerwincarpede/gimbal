import type { ReactNode } from "react";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { HostContext } from "../app/platform";
import type { Action, Platform } from "../runtime/types";
import { mockCommands } from "../test/mockCommands";
import { AddMenu, Adder } from "./AddItem";
import { forgetInstalledApps } from "./apps";

const SLACK = { kind: "bundleId", id: "com.tinyspeck.slackmacgap" } as const;

function host(platform: Platform) {
  return ({ children }: { children: ReactNode }) => (
    <HostContext.Provider value={{ platform, wayland: false }}>{children}</HostContext.Provider>
  );
}

/** A backend with Slack installed and a folder picker that answers `picked`. */
function backend(picked: () => string | null = () => "/Users/me/Code/gimbal") {
  return mockCommands({
    workspace_request: () => [{ name: "Slack", app: SLACK }, { name: "Figma", app: { kind: "bundleId", id: "com.figma.Desktop" } }],
    runtime_request: ({ request }) => {
      if (request.kind === "isTrusted") return false;
      if (request.kind === "pickFolder") return picked();
      throw new Error(`Unexpected ${request.kind}`);
    },
  });
}

beforeEach(() => {
  forgetInstalledApps();
  vi.spyOn(crypto, "randomUUID").mockReturnValue("1-2-3-4-5");
});

describe("AddMenu", () => {
  it("opens the four kinds and reports the one chosen", () => {
    const onChoose = vi.fn();
    render(<AddMenu onChoose={onChoose} />);
    const button = screen.getByRole("button", { name: "Add" });
    expect(button).toHaveAttribute("aria-expanded", "false");
    fireEvent.click(button);
    expect(button).toHaveAttribute("aria-expanded", "true");
    const items = within(screen.getByRole("menu")).getAllByRole("menuitem");
    expect(items.map((item) => item.textContent)).toEqual([
      "AppChoose from your apps",
      "FolderOpens in Finder",
      "WebsiteAny address, including raycast:// links",
      "CommandRuns a script you trust",
    ]);
    fireEvent.click(screen.getByRole("menuitem", { name: /Website/ }));
    expect(onChoose).toHaveBeenCalledWith("url");
    expect(screen.queryByRole("menu")).not.toBeInTheDocument();
  });

  it("names this platform's file manager and takes a label", () => {
    render(<AddMenu onChoose={() => {}} label="Add item" />, { wrapper: host("linux") });
    fireEvent.click(screen.getByRole("button", { name: "Add item" }));
    expect(screen.getByRole("menuitem", { name: /Folder/ })).toHaveTextContent("Opens in Files");
  });

  it("closes with Escape, a click outside or a second click", () => {
    render(
      <>
        <AddMenu onChoose={() => {}} />
        <p>Outside</p>
      </>,
    );
    const button = screen.getByRole("button", { name: "Add" });

    fireEvent.click(button);
    fireEvent.keyDown(screen.getByRole("menu"), { key: "Escape" });
    expect(screen.queryByRole("menu")).not.toBeInTheDocument();
    // Escape on a closed menu does nothing.
    fireEvent.keyDown(button, { key: "Escape" });

    fireEvent.click(button);
    fireEvent.mouseDown(screen.getByRole("menuitem", { name: /App/ }));
    expect(screen.getByRole("menu")).toBeInTheDocument();
    fireEvent.mouseDown(screen.getByText("Outside"));
    expect(screen.queryByRole("menu")).not.toBeInTheDocument();

    fireEvent.click(button);
    fireEvent.click(button);
    expect(screen.queryByRole("menu")).not.toBeInTheDocument();
  });
});

describe("Adder", () => {
  it("adds a picked app for this platform only", async () => {
    backend();
    const onAdd = vi.fn();
    render(<Adder kind="app" taken={[SLACK]} onAdd={onAdd} onClose={() => {}} />);
    const list = screen.getByRole("list", { name: "Installed apps" });
    const slack = (await within(list).findByText("Slack")).closest("button");
    expect(slack).toBeDisabled();
    fireEvent.click(within(list).getByText("Figma"));
    expect(onAdd).toHaveBeenCalledWith({
      id: "1-2-3-4-5",
      label: "Figma",
      targets: { macos: { type: "app", app: { kind: "bundleId", id: "com.figma.Desktop" } }, windows: { type: "unavailable" }, linux: { type: "unavailable" } },
    });
  });

  it("adds a chosen folder named after its last part", async () => {
    const calls = backend();
    const onAdd = vi.fn();
    render(<Adder kind="folder" taken={[]} onAdd={onAdd} onClose={() => {}} />);
    expect(screen.getByText("Add a folder")).toBeInTheDocument();
    expect(screen.getByText("It opens in Finder.")).toBeInTheDocument();
    expect(screen.getByLabelText("Folder")).toHaveAttribute("placeholder", "~/Projects");

    fireEvent.click(screen.getByRole("button", { name: "Add folder" }));
    expect(screen.getByRole("alert")).toHaveTextContent("Choose a folder.");

    fireEvent.click(screen.getByRole("button", { name: "Choose folder…" }));
    await waitFor(() => expect(screen.getByLabelText("Folder")).toHaveValue("/Users/me/Code/gimbal"));
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(calls.map((call) => call.payload)).toContainEqual({ request: { kind: "pickFolder" } });

    fireEvent.click(screen.getByRole("button", { name: "Add folder" }));
    expect(onAdd).toHaveBeenLastCalledWith(
      expect.objectContaining({ label: "gimbal", targets: expect.objectContaining({ macos: { type: "folder", path: "/Users/me/Code/gimbal" } }) }),
    );

    fireEvent.change(screen.getByLabelText("Name"), { target: { value: " Gimbal source " } });
    fireEvent.click(screen.getByRole("button", { name: "Add folder" }));
    expect(onAdd).toHaveBeenLastCalledWith(expect.objectContaining({ label: "Gimbal source" }));
  });

  it("names a Windows folder from its path, or the path itself for a root", () => {
    const onAdd = vi.fn();
    render(<Adder kind="folder" taken={[]} onAdd={onAdd} onClose={() => {}} />, { wrapper: host("windows") });
    expect(screen.getByText("It opens in File Explorer.")).toBeInTheDocument();
    const folder = screen.getByLabelText("Folder");
    expect(folder).toHaveAttribute("placeholder", "C:\\Users\\you\\Projects");
    fireEvent.change(folder, { target: { value: "C:\\Users\\me\\Projects\\" } });
    fireEvent.click(screen.getByRole("button", { name: "Add folder" }));
    expect(onAdd).toHaveBeenLastCalledWith(expect.objectContaining({ label: "Projects", targets: expect.objectContaining({ windows: { type: "folder", path: "C:\\Users\\me\\Projects\\" } }) }));
    fireEvent.change(folder, { target: { value: "/" } });
    fireEvent.click(screen.getByRole("button", { name: "Add folder" }));
    expect(onAdd).toHaveBeenLastCalledWith(expect.objectContaining({ label: "/" }));
  });

  it("keeps the folder when the picker is cancelled, and shows a picker failure", async () => {
    let answer: () => string | null = () => null;
    const calls = backend(() => answer());
    render(<Adder kind="folder" taken={[]} onAdd={() => {}} onClose={() => {}} />);
    fireEvent.click(screen.getByRole("button", { name: "Choose folder…" }));
    await waitFor(() => expect(calls).toHaveLength(1));
    await act(async () => {});
    expect(screen.getByLabelText("Folder")).toHaveValue("");
    answer = () => {
      throw new Error("No picker here");
    };
    fireEvent.click(screen.getByRole("button", { name: "Choose folder…" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("No picker here");
  });

  it("checks a website address and names it after its host", () => {
    const onAdd = vi.fn();
    const onClose = vi.fn();
    render(<Adder kind="url" taken={[]} onAdd={onAdd} onClose={onClose} />);
    expect(screen.getByText("Add a website")).toBeInTheDocument();
    const address = screen.getByLabelText("Address");
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Add website" }));
    expect(screen.getByRole("alert")).toHaveTextContent("Enter a full address, such as https://example.com");
    expect(onAdd).not.toHaveBeenCalled();

    fireEvent.change(address, { target: { value: "linear.app" } });
    expect(address).toHaveAttribute("aria-invalid", "true");
    expect(screen.getByRole("alert")).toHaveTextContent("Enter a full address, such as https://example.com");

    fireEvent.change(address, { target: { value: " https://linear.app/acme " } });
    expect(address).toHaveAttribute("aria-invalid", "false");
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Add website" }));
    expect(onAdd).toHaveBeenLastCalledWith(
      expect.objectContaining({ label: "linear.app", targets: expect.objectContaining({ macos: { type: "url", url: "https://linear.app/acme" } }) }),
    );

    fireEvent.change(screen.getByLabelText("Name"), { target: { value: "Linear" } });
    fireEvent.click(screen.getByRole("button", { name: "Add website" }));
    expect(onAdd).toHaveBeenLastCalledWith(expect.objectContaining({ label: "Linear" }));

    fireEvent.click(screen.getByRole("button", { name: "Close" }));
    expect(onClose).toHaveBeenCalled();
  });

  it("names a link without a host after the address itself", () => {
    const onAdd = vi.fn();
    render(<Adder kind="url" taken={[]} onAdd={onAdd} onClose={() => {}} />);
    fireEvent.change(screen.getByLabelText("Address"), { target: { value: "mailto:me@example.com" } });
    fireEvent.click(screen.getByRole("button", { name: "Add website" }));
    expect(onAdd).toHaveBeenLastCalledWith(expect.objectContaining({ label: "mailto:me@example.com" }));
  });

  it("keeps the address as the name when it cannot be parsed", () => {
    const onAdd = vi.fn();
    const parse = vi.spyOn(globalThis, "URL").mockImplementation(() => {
      throw new TypeError("Invalid URL");
    });
    render(<Adder kind="url" taken={[]} onAdd={onAdd} onClose={() => {}} />);
    fireEvent.change(screen.getByLabelText("Address"), { target: { value: "raycast://extensions/x" } });
    fireEvent.click(screen.getByRole("button", { name: "Add website" }));
    parse.mockRestore();
    expect(onAdd).toHaveBeenLastCalledWith(expect.objectContaining({ label: "raycast://extensions/x" }));
  });

  it("adds a shell command named after its first line", async () => {
    const calls = backend();
    const onAdd = vi.fn<(action: Action) => void>();
    render(<Adder kind="command" taken={[]} onAdd={onAdd} onClose={() => {}} />, { wrapper: host("linux") });
    expect(screen.getByText("Add a command")).toBeInTheDocument();
    expect(await screen.findByText("Not trusted yet.")).toBeInTheDocument();
    expect(calls.map((call) => call.payload)).toContainEqual({ request: expect.objectContaining({ kind: "isTrusted" }) });

    fireEvent.click(screen.getByRole("button", { name: "Add command" }));
    expect(screen.getByRole("alert")).toHaveTextContent("Enter a command to run.");

    fireEvent.change(screen.getByLabelText("Run in folder (optional)"), { target: { value: "~/app" } });
    fireEvent.change(screen.getByLabelText("Command"), { target: { value: "docker compose up --build --remove-orphans now\nnpm start" } });
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Add command" }));
    const added = onAdd.mock.lastCall?.[0];
    expect(added?.label).toBe("docker compose up --build --remove-orpha");
    expect(added?.targets.linux).toEqual({
      type: "command",
      command: expect.objectContaining({ mode: "shell", script: "docker compose up --build --remove-orphans now\nnpm start", cwd: "~/app" }),
    });

    fireEvent.change(screen.getByLabelText("Run in folder (optional)"), { target: { value: "" } });
    fireEvent.change(screen.getByLabelText("Name"), { target: { value: "Start services" } });
    fireEvent.click(screen.getByRole("button", { name: "Add command" }));
    expect(onAdd.mock.lastCall?.[0]).toEqual(expect.objectContaining({ label: "Start services", targets: expect.objectContaining({ linux: expect.objectContaining({ command: expect.objectContaining({ cwd: null }) }) }) }));
    await act(async () => {});
  });
});
