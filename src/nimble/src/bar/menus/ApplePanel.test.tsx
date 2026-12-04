import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { mockCommands } from "../../test/mockCommands";
import { ApplePanel } from "./ApplePanel";

const NAMES = [
  "About This Mac", "System Settings…", "App Store…", "Force Quit…", "Sleep", "Restart…", "Shut Down…",
  "Lock Screen", "Log Out…", "Nimble Settings…", "Recover windows", "Show menu bar",
];

it("lists every Apple menu item and the Nimble ones, under the Mac's name", async () => {
  mockCommands({ menus: () => ({ model: "MacBook Pro", version: "27.2" }) });
  render(<ApplePanel onRun={() => {}} />);
  expect(await screen.findByText("MacBook Pro")).toBeInTheDocument();
  expect(screen.getByText("macOS 27.2")).toBeInTheDocument();
  const items = within(screen.getByRole("menu", { name: "Apple menu" })).getAllByRole("menuitem");
  expect(items.map((item) => item.textContent?.replace(/[⌥⌘⎋⌃⇧Q]+$/, ""))).toEqual(NAMES);
  expect(screen.getByRole("group", { name: "Nimble" })).toContainElement(screen.getByRole("menuitem", { name: "Show menu bar" }));
  expect(screen.getByRole("menuitem", { name: "Force Quit…" })).toHaveAttribute("aria-keyshortcuts", "Alt+Meta+Escape");
});

it("shows Nimble's mark before the Nimble section and a laptop in the header", () => {
  mockCommands({ menus: () => ({ model: "Mac", version: "" }) });
  const { container } = render(<ApplePanel onRun={() => {}} />);
  expect(container.querySelector(".bar-apple-label svg.mark")).not.toBeNull();
  expect(container.querySelectorAll(".bar-apple-label")).toHaveLength(1);
  expect(container.querySelector(".bar-apple-mark svg")).not.toBeNull();
});

it("asks macOS for the header once and works when it cannot answer", async () => {
  const calls = mockCommands({ menus: () => { throw new Error("no profile"); } });
  render(<ApplePanel onRun={() => {}} />);
  expect(screen.getByText("This Mac")).toBeInTheDocument();
  await waitFor(() => expect(calls).toContainEqual({ cmd: "menus", payload: { request: { kind: "appleHeader" } } }));
  expect(screen.queryByText(/^macOS/)).not.toBeInTheDocument();
  expect(screen.getByRole("menuitem", { name: "Sleep" })).toBeInTheDocument();
});

it("starts on the first item and moves with the arrows, Tab, Home and End, wrapping at the ends", () => {
  mockCommands({ menus: () => ({ model: "Mac", version: "" }) });
  render(<ApplePanel onRun={() => {}} />);
  const item = (name: string) => screen.getByRole("menuitem", { name });
  expect(item("About This Mac")).toHaveFocus();
  fireEvent.keyDown(item("About This Mac"), { key: "ArrowDown" });
  expect(item("System Settings…")).toHaveFocus();
  fireEvent.keyDown(item("System Settings…"), { key: "ArrowUp" });
  fireEvent.keyDown(item("About This Mac"), { key: "ArrowUp" });
  expect(item("Show menu bar")).toHaveFocus();
  fireEvent.keyDown(item("Show menu bar"), { key: "Tab" });
  expect(item("About This Mac")).toHaveFocus();
  fireEvent.keyDown(item("About This Mac"), { key: "Tab", shiftKey: true });
  expect(item("Show menu bar")).toHaveFocus();
  fireEvent.keyDown(item("Show menu bar"), { key: "Home" });
  expect(item("About This Mac")).toHaveFocus();
  fireEvent.keyDown(item("About This Mac"), { key: "End" });
  expect(item("Show menu bar")).toHaveFocus();
  fireEvent.keyDown(item("Show menu bar"), { key: "a" });
  expect(item("Show menu bar")).toHaveFocus();
});

it("runs the item that is chosen", () => {
  mockCommands({ menus: () => ({ model: "Mac", version: "" }) });
  const onRun = vi.fn();
  render(<ApplePanel onRun={onRun} />);
  fireEvent.click(screen.getByRole("menuitem", { name: "Restart…" }));
  fireEvent.click(screen.getByRole("menuitem", { name: "Recover windows" }));
  expect(onRun.mock.calls).toEqual([["restart"], ["recoverWindows"]]);
});
