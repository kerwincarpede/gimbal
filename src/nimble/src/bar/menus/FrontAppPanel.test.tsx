import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { mockCommands } from "../../test/mockCommands";
import type { BarFrontApp } from "../api";
import type { FrontAppDetail } from "./api";
import { FrontAppPanel } from "./FrontAppPanel";

const app: BarFrontApp = { pid: 42, name: "Notes", bundleId: "com.apple.Notes", icon: "data:image/png;base64,AAAA" };

const detail: FrontAppDetail = {
  accessible: true,
  windows: [
    { id: 7, title: "Groceries", workspace: "Home", minimized: false },
    { id: 8, title: "", workspace: null, minimized: true },
  ],
  others: [
    { bundleId: "com.apple.Safari", name: "Safari", windows: 2, icon: "data:image/png;base64,BBBB" },
    { bundleId: "com.apple.Mail", name: "Mail", windows: 1, icon: null },
  ],
};

it("lists Hide and Quit, the windows with their Workspaces and the other apps in the Workspace", async () => {
  const calls = mockCommands({ menus: () => detail });
  render(<FrontAppPanel app={app} workspace="Code" onRun={() => {}} />);
  const menu = screen.getByRole("menu", { name: "Notes menu" });
  expect(await within(menu).findByRole("menuitem", { name: /Groceries/ })).toHaveTextContent("Home");
  expect(within(menu).getAllByRole("menuitem").map((item) => item.textContent)).toEqual([
    "Hide Notes⌘H", "Quit Notes⌘Q", "GroceriesHome", "Untitled", "Safari2", "Mail1",
  ]);
  expect(within(menu).getByRole("group", { name: "Also in Code" })).toBeInTheDocument();
  expect(within(menu).getByRole("menuitem", { name: /Untitled/ })).toHaveAttribute("data-minimized", "true");
  expect(within(menu).getByRole("menuitem", { name: /Hide/ })).toHaveAttribute("aria-keyshortcuts", "Meta+H");
  expect(calls.filter(({ cmd }) => cmd === "menus")).toEqual([
    { cmd: "menus", payload: { request: { kind: "frontApp", pid: 42, workspace: "Code" } } },
  ]);
  expect(screen.queryByRole("note")).not.toBeInTheDocument();
});

it("starts on Hide and moves with the arrows, Tab, Home and End, wrapping at the ends", async () => {
  mockCommands({ menus: () => detail });
  render(<FrontAppPanel app={app} workspace="Code" onRun={() => {}} />);
  await screen.findByRole("menuitem", { name: /Groceries/ });
  const item = (name: RegExp) => screen.getByRole("menuitem", { name });
  expect(item(/Hide/)).toHaveFocus();
  fireEvent.keyDown(item(/Hide/), { key: "ArrowDown" });
  expect(item(/Quit/)).toHaveFocus();
  fireEvent.keyDown(item(/Quit/), { key: "ArrowUp" });
  fireEvent.keyDown(item(/Hide/), { key: "ArrowUp" });
  expect(item(/Mail/)).toHaveFocus();
  fireEvent.keyDown(item(/Mail/), { key: "Tab" });
  expect(item(/Hide/)).toHaveFocus();
  fireEvent.keyDown(item(/Hide/), { key: "End" });
  expect(item(/Mail/)).toHaveFocus();
  fireEvent.keyDown(item(/Mail/), { key: "Home" });
  expect(item(/Hide/)).toHaveFocus();
});

it("sends each choice as its own request", async () => {
  mockCommands({ menus: () => detail });
  const onRun = vi.fn();
  render(<FrontAppPanel app={app} workspace="Code" onRun={onRun} />);
  fireEvent.click(await screen.findByRole("menuitem", { name: /Groceries/ }));
  fireEvent.click(screen.getByRole("menuitem", { name: /Untitled/ }));
  fireEvent.click(screen.getByRole("menuitem", { name: /Safari/ }));
  fireEvent.click(screen.getByRole("menuitem", { name: /Hide/ }));
  fireEvent.click(screen.getByRole("menuitem", { name: /Quit/ }));
  expect(onRun.mock.calls.map(([request]) => request)).toEqual([
    { kind: "focusWindow", pid: 42, window: 7, workspace: "Home" },
    { kind: "focusWindow", pid: 42, window: 8, workspace: null },
    { kind: "activateApp", bundleId: "com.apple.Safari" },
    { kind: "hideApp", pid: 42 },
    { kind: "quitApp", pid: 42 },
  ]);
});

it("leaves out the other apps while window management is off", async () => {
  const calls = mockCommands({ menus: () => ({ ...detail, others: [] }) });
  render(<FrontAppPanel app={app} workspace={null} onRun={() => {}} />);
  await screen.findByRole("menuitem", { name: /Groceries/ });
  expect(screen.queryByRole("group", { name: /Also in/ })).not.toBeInTheDocument();
  expect(calls).toContainEqual({ cmd: "menus", payload: { request: { kind: "frontApp", pid: 42, workspace: null } } });
});

it("points to the Accessibility permission when the windows cannot be read", async () => {
  const calls = mockCommands({
    menus: () => ({ accessible: false, windows: [], others: [] }),
    runtime_request: () => null,
  });
  render(<FrontAppPanel app={app} workspace="Code" onRun={() => {}} />);
  expect(await screen.findByText(/Allow Nimble in Accessibility/)).toBeInTheDocument();
  expect(screen.getByRole("menuitem", { name: /Hide/ })).toBeInTheDocument();
  fireEvent.click(screen.getByRole("menuitem", { name: "Open Permissions" }));
  await waitFor(() => expect(calls).toContainEqual({
    cmd: "runtime_request",
    payload: { request: { kind: "openPermission", which: "accessibility" } },
  }));
});

it("reaches the Accessibility link by keyboard and activates it", async () => {
  const calls = mockCommands({
    menus: () => ({ accessible: false, windows: [], others: [] }),
    runtime_request: () => null,
  });
  render(<FrontAppPanel app={app} workspace="Code" onRun={() => {}} />);
  const link = await screen.findByRole("menuitem", { name: "Open Permissions" });
  const hide = screen.getByRole("menuitem", { name: /Hide/ });
  expect(hide).toHaveFocus();
  fireEvent.keyDown(hide, { key: "Tab" });
  fireEvent.keyDown(document.activeElement as Element, { key: "Tab" });
  expect(link).toHaveFocus();
  fireEvent.keyDown(link, { key: "Tab" });
  expect(hide).toHaveFocus();
  fireEvent.keyDown(hide, { key: "Tab", shiftKey: true });
  expect(link).toHaveFocus();
  fireEvent.click(link);
  await waitFor(() => expect(calls).toContainEqual({
    cmd: "runtime_request",
    payload: { request: { kind: "openPermission", which: "accessibility" } },
  }));
});

it("still offers Hide and Quit when the windows cannot be read at all", async () => {
  mockCommands({ menus: () => { throw new Error("no answer"); } });
  render(<FrontAppPanel app={app} workspace="Code" onRun={() => {}} />);
  expect(await screen.findByRole("note")).toHaveTextContent("Could not read this app's windows.");
  expect(screen.getByRole("menuitem", { name: /Quit/ })).toBeInTheDocument();
});

it("shows a plain icon when macOS gave none", async () => {
  mockCommands({ menus: () => detail });
  const { container } = render(<FrontAppPanel app={{ ...app, icon: null }} workspace="Code" onRun={() => {}} />);
  await screen.findByRole("menuitem", { name: /Groceries/ });
  expect(container.querySelector(".bar-front-header img")).toBeNull();
  expect(container.querySelector(".bar-front-header .bar-app-icon-blank")).not.toBeNull();
});
