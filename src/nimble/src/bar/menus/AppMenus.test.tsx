import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { mockCommands } from "../../test/mockCommands";
import type { MenuEntry, MenuTitle } from "./api";
import { AppMenus } from "./AppMenus";

const titles: MenuTitle[] = [
  { index: 1, title: "Notes" },
  { index: 3, title: "File" },
  { index: 4, title: "Edit" },
];

const entry = (index: number, title: string, rest: Partial<MenuEntry> = {}): MenuEntry => ({
  index, title, separator: false, enabled: true, mark: null, shortcut: null, submenu: false, ...rest,
});

/** The menus of a pretend app, by the path of the item that opens each. */
const menusByPath: Record<string, MenuEntry[]> = {
  "1": [entry(0, "About Notes"), entry(1, "", { separator: true, enabled: false }), entry(2, "Quit Notes", { shortcut: "⌘Q" })],
  "3": [
    entry(0, "New Note", { shortcut: "⌘N" }),
    entry(1, "", { separator: true, enabled: false }),
    entry(2, "Open Recent", { submenu: true }),
    entry(3, "Print…", { enabled: false, shortcut: "⌘P" }),
  ],
  "3.2": [entry(0, "Groceries"), entry(1, "Plans", { submenu: true })],
  "3.2.1": [entry(0, "Week 1")],
  "4": [entry(0, "Bold", { mark: "check", shortcut: "⌘B" }), entry(1, "Italic", { mark: "mixed" }), entry(2, "Undo")],
};

function mockApp(overrides: Record<string, MenuEntry[] | Error | Promise<MenuEntry[]>> = {}) {
  return mockCommands({
    menus: ({ request }) => {
      if (request.kind === "menuBar") return titles as never;
      if (request.kind !== "menuItems") throw new Error("unexpected");
      const answer = overrides[request.path.join(".")] ?? menusByPath[request.path.join(".")];
      if (answer instanceof Error) throw answer;
      return (answer ?? []) as never;
    },
  });
}

const reads = (calls: { cmd: string; payload?: unknown }[]) =>
  calls.filter(({ cmd, payload }) => cmd === "menus" && (payload as { request: { kind: string } }).request.kind === "menuItems")
    .map(({ payload }) => (payload as { request: { path: number[] } }).request.path.join("."));

const chip = (name: string) => screen.findByRole("menuitem", { name });

it("draws a chip for each of the app's menus and reads none until one opens", async () => {
  const calls = mockApp();
  render(<AppMenus pid={42} onRun={() => {}} />);
  const bar = await screen.findByRole("menubar", { name: "App menus" });
  expect(within(bar).getAllByRole("menuitem").map((item) => item.textContent)).toEqual(["Notes", "File", "Edit"]);
  expect(calls.filter(({ cmd }) => cmd === "menus").map(({ payload }) => payload)).toEqual([
    { request: { kind: "menuBar", pid: 42 } },
  ]);
  expect(screen.queryByRole("menu")).not.toBeInTheDocument();
});

it("draws nothing for an app with no menus, or without Accessibility", async () => {
  const calls = mockCommands({ menus: () => [] });
  const { container } = render(<AppMenus pid={42} onRun={() => {}} />);
  await waitFor(() => expect(calls).toHaveLength(1));
  expect(container).toBeEmptyDOMElement();
});

it("draws nothing when the menus cannot be read", async () => {
  const calls = mockCommands({ menus: () => { throw new Error("no answer"); } });
  const { container } = render(<AppMenus pid={42} onRun={() => {}} />);
  await waitFor(() => expect(calls).toHaveLength(1));
  expect(container).toBeEmptyDOMElement();
});

it("opens a menu with its items, shortcuts, separators and marks, and closes it on a second choice", async () => {
  const calls = mockApp();
  render(<AppMenus pid={42} onRun={() => {}} />);
  const file = await chip("File");
  fireEvent.click(file, { detail: 1 });
  const menu = await screen.findByRole("menu", { name: "File" });
  expect(file).toHaveAttribute("aria-expanded", "true");
  await within(menu).findByRole("menuitem", { name: /New Note/ });
  expect(within(menu).getAllByRole("menuitem").map((item) => item.textContent)).toEqual([
    "New Note⌘N", "Open Recent›", "Print…⌘P",
  ]);
  expect(within(menu).getByRole("separator")).toBeInTheDocument();
  expect(within(menu).getByRole("menuitem", { name: /Print/ })).toBeDisabled();
  expect(within(menu).getByRole("menuitem", { name: /Open Recent/ })).toHaveAttribute("aria-haspopup", "menu");
  // A click leaves focus alone; only the keyboard goes into the menu.
  expect(within(menu).getByRole("menuitem", { name: /New Note/ })).not.toHaveFocus();
  expect(reads(calls)).toEqual(["3"]);
  fireEvent.click(file, { detail: 1 });
  expect(screen.queryByRole("menu")).not.toBeInTheDocument();
  expect(file).toHaveAttribute("aria-expanded", "false");
});

it("shows a mark as a checked item", async () => {
  mockApp();
  render(<AppMenus pid={42} onRun={() => {}} />);
  fireEvent.click(await chip("Edit"), { detail: 1 });
  const menu = await screen.findByRole("menu", { name: "Edit" });
  expect(await within(menu).findByRole("menuitemcheckbox", { name: /Bold/ })).toHaveAttribute("aria-checked", "true");
  expect(within(menu).getByRole("menuitemcheckbox", { name: /Italic/ })).toHaveAttribute("aria-checked", "mixed");
  expect(within(menu).getByRole("menuitem", { name: "Undo" })).not.toHaveAttribute("aria-checked");
});

it("opens another menu in place of the first", async () => {
  const calls = mockApp();
  render(<AppMenus pid={42} onRun={() => {}} />);
  fireEvent.click(await chip("File"), { detail: 1 });
  await screen.findByRole("menuitem", { name: /New Note/ });
  fireEvent.click(screen.getByRole("menuitem", { name: "Edit" }), { detail: 1 });
  await screen.findByRole("menuitemcheckbox", { name: /Bold/ });
  expect(screen.getAllByRole("menu")).toHaveLength(1);
  expect(screen.queryByRole("menuitem", { name: /New Note/ })).not.toBeInTheDocument();
  expect(reads(calls)).toEqual(["3", "4"]);
});

it("reads a submenu only when it opens, and presses an item by its path and title", async () => {
  const calls = mockApp();
  const onRun = vi.fn();
  render(<AppMenus pid={42} onRun={onRun} />);
  fireEvent.click(await chip("File"), { detail: 1 });
  const recent = await screen.findByRole("menuitem", { name: /Open Recent/ });
  expect(reads(calls)).toEqual(["3"]);
  fireEvent.click(recent);
  const sub = await screen.findByRole("menu", { name: "Open Recent" });
  expect(recent).toHaveAttribute("aria-expanded", "true");
  expect(reads(calls)).toEqual(["3", "3.2"]);
  fireEvent.click(within(sub).getByRole("menuitem", { name: "Groceries" }));
  expect(onRun).toHaveBeenLastCalledWith({ kind: "pressMenuItem", pid: 42, path: [3, 2, 0], title: "Groceries" });
  fireEvent.click(screen.getByRole("menuitem", { name: /New Note/ }));
  expect(onRun).toHaveBeenLastCalledWith({ kind: "pressMenuItem", pid: 42, path: [3, 0], title: "New Note" });
  // A second choice folds the submenu away.
  fireEvent.click(recent);
  expect(screen.queryByRole("menu", { name: "Open Recent" })).not.toBeInTheDocument();
  expect(recent).toHaveAttribute("aria-expanded", "false");
});

it("does not press an item that is not available", async () => {
  mockApp();
  const onRun = vi.fn();
  render(<AppMenus pid={42} onRun={onRun} />);
  fireEvent.click(await chip("File"), { detail: 1 });
  fireEvent.click(await screen.findByRole("menuitem", { name: /Print/ }));
  expect(onRun).not.toHaveBeenCalled();
});

it("opens a menu from the keyboard and goes down into it", async () => {
  mockApp();
  render(<AppMenus pid={42} onRun={() => {}} />);
  const file = await chip("File");
  file.focus();
  // Return on a chip clicks it, with no pointer detail.
  fireEvent.click(file, { detail: 0 });
  const first = await screen.findByRole("menuitem", { name: /New Note/ });
  await waitFor(() => expect(first).toHaveFocus());
  fireEvent.click(file, { detail: 1 });
  fireEvent.keyDown(file, { key: "ArrowDown" });
  await waitFor(() => expect(screen.getByRole("menuitem", { name: /New Note/ })).toHaveFocus());
  // Already open: the arrow only moves in.
  file.focus();
  fireEvent.keyDown(file, { key: "ArrowDown" });
  expect(screen.getByRole("menuitem", { name: /New Note/ })).toHaveFocus();
});

it("moves between chips with the sideways arrows, wrapping, and takes an open menu along", async () => {
  const calls = mockApp();
  render(<AppMenus pid={42} onRun={() => {}} />);
  const notes = await chip("Notes");
  const file = screen.getByRole("menuitem", { name: "File" });
  const edit = screen.getByRole("menuitem", { name: "Edit" });
  notes.focus();
  fireEvent.keyDown(notes, { key: "ArrowLeft" });
  expect(edit).toHaveFocus();
  fireEvent.keyDown(edit, { key: "ArrowRight" });
  expect(notes).toHaveFocus();
  fireEvent.keyDown(notes, { key: "ArrowRight" });
  expect(file).toHaveFocus();
  expect(reads(calls)).toEqual([]);
  fireEvent.keyDown(file, { key: "ArrowDown" });
  await screen.findByRole("menuitem", { name: /New Note/ });
  file.focus();
  fireEvent.keyDown(file, { key: "ArrowRight" });
  expect(edit).toHaveFocus();
  expect(await screen.findByRole("menu", { name: "Edit" })).toBeInTheDocument();
  expect(edit).toHaveAttribute("aria-expanded", "true");
  expect(reads(calls)).toEqual(["3", "4"]);
});

it("opens and leaves a submenu with the sideways arrows", async () => {
  const calls = mockApp();
  render(<AppMenus pid={42} onRun={() => {}} />);
  const file = await chip("File");
  file.focus();
  fireEvent.keyDown(file, { key: "ArrowDown" });
  const recent = await screen.findByRole("menuitem", { name: /Open Recent/ });
  recent.focus();
  fireEvent.keyDown(recent, { key: "ArrowRight" });
  const groceries = await screen.findByRole("menuitem", { name: "Groceries" });
  await waitFor(() => expect(groceries).toHaveFocus());
  // A second level, then back out one level at a time.
  const plans = screen.getByRole("menuitem", { name: /Plans/ });
  plans.focus();
  fireEvent.keyDown(plans, { key: "ArrowRight" });
  const week = await screen.findByRole("menuitem", { name: "Week 1" });
  await waitFor(() => expect(week).toHaveFocus());
  fireEvent.keyDown(week, { key: "ArrowLeft" });
  expect(screen.queryByRole("menuitem", { name: "Week 1" })).not.toBeInTheDocument();
  expect(plans).toHaveFocus();
  // Right again on an open submenu only moves in.
  fireEvent.keyDown(plans, { key: "ArrowRight" });
  await screen.findByRole("menuitem", { name: "Week 1" });
  fireEvent.keyDown(recent, { key: "ArrowRight" });
  expect(groceries).toHaveFocus();
  fireEvent.keyDown(groceries, { key: "ArrowLeft" });
  expect(recent).toHaveFocus();
  expect(screen.queryByRole("menuitem", { name: "Groceries" })).not.toBeInTheDocument();
  expect(reads(calls)).toEqual(["3", "3.2", "3.2.1", "3.2.1"]);
});

it("goes to the neighbouring menu from the top level of a menu, keeping the keyboard in it", async () => {
  mockApp();
  render(<AppMenus pid={42} onRun={() => {}} />);
  const file = await chip("File");
  file.focus();
  fireEvent.keyDown(file, { key: "ArrowDown" });
  const newNote = await screen.findByRole("menuitem", { name: /New Note/ });
  fireEvent.keyDown(newNote, { key: "ArrowRight" });
  const bold = await screen.findByRole("menuitemcheckbox", { name: /Bold/ });
  await waitFor(() => expect(bold).toHaveFocus());
  expect(screen.getByRole("menuitem", { name: "Edit" })).toHaveAttribute("aria-expanded", "true");
  fireEvent.keyDown(bold, { key: "ArrowLeft" });
  const back = await screen.findByRole("menuitem", { name: /New Note/ });
  await waitFor(() => expect(back).toHaveFocus());
  expect(file).toHaveAttribute("aria-expanded", "true");
});

it("leaves the other keys to the panel", async () => {
  mockApp();
  const onKeyDown = vi.fn();
  render(<div onKeyDown={onKeyDown}><AppMenus pid={42} onRun={() => {}} /></div>);
  const file = await chip("File");
  fireEvent.keyDown(file, { key: "Tab" });
  fireEvent.click(file, { detail: 1 });
  const item = await screen.findByRole("menuitem", { name: /New Note/ });
  fireEvent.keyDown(item, { key: "ArrowDown" });
  expect(onKeyDown).toHaveBeenCalledTimes(2);
  fireEvent.keyDown(file, { key: "ArrowRight" });
  expect(onKeyDown).toHaveBeenCalledTimes(2);
});

it("says so when a menu cannot be read, and drops an answer for a menu that is no longer open", async () => {
  let release: (items: MenuEntry[]) => void = () => {};
  mockApp({
    "3": new Promise<MenuEntry[]>((resolve) => { release = resolve; }),
    "4": new Error("The menu changed. Open it again."),
  });
  render(<AppMenus pid={42} onRun={() => {}} />);
  fireEvent.click(await chip("File"), { detail: 1 });
  fireEvent.click(screen.getByRole("menuitem", { name: "Edit" }), { detail: 1 });
  expect(await screen.findByRole("note")).toHaveTextContent("Could not read this menu.");
  release(menusByPath["3"]);
  await new Promise((resolve) => setTimeout(resolve, 0));
  expect(screen.queryByRole("menuitem", { name: /New Note/ })).not.toBeInTheDocument();
  expect(screen.getByRole("menu", { name: "Edit" })).toBeInTheDocument();
});
