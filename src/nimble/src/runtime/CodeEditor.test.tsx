import { Text } from "@codemirror/state";
import { emit } from "@tauri-apps/api/event";
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeAll, describe, expect, it, vi } from "vitest";
import { ToastProvider } from "../app/toasts";
import { mockCommands, type CommandCall } from "../test/mockCommands";
import type { RuntimeRequest } from "./api";
import { CONFIG_CHANGED_EVENT } from "./api";
import CodeEditor from "./CodeEditor";
import { diagnostics, position } from "./textErrors";
import type { TextError } from "./types";

beforeAll(() => {
  // jsdom has no layout; CodeMirror only measures with these.
  const rects = () => ({ length: 0, item: () => null, [Symbol.iterator]: [][Symbol.iterator] }) as unknown as DOMRectList;
  Range.prototype.getClientRects ??= rects;
  Range.prototype.getBoundingClientRect ??= () => new DOMRect();
});

function requests(calls: CommandCall[], kind: RuntimeRequest["kind"]): RuntimeRequest[] {
  return calls
    .map((call) => (call.payload as { request?: RuntimeRequest } | undefined)?.request)
    .filter((request): request is RuntimeRequest => request?.kind === kind);
}

function backend(problems: () => TextError[], saved = true): CommandCall[] {
  let text = "version = 1\n";
  return mockCommands({
    runtime_request: ({ request }) => {
      switch (request.kind) {
        case "readFile":
          return { text, revision: "f1" };
        case "checkFile":
          return problems();
        case "saveFile":
          text = request.text;
          return saved ? { saved: true, revision: "r2", errors: [] } : { saved: false, errors: problems() };
        default:
          throw new Error(`Unexpected ${request.kind}`);
      }
    },
  });
}

function editor(onClose = vi.fn()) {
  render(
    <ToastProvider>
      <CodeEditor file="leaders" onClose={onClose} />
    </ToastProvider>,
  );
  return onClose;
}

describe("CodeEditor", () => {
  it("places Rust's 1-based lines and columns in the document", () => {
    const doc = Text.of(["version = 1", "name = "]);
    expect(position(doc, 2, 8)).toBe(19);
    expect(position(doc, 9, 99)).toBe(doc.length);
    expect(position(doc, 0, 0)).toBe(0);
    expect(diagnostics(doc, [{ line: 2, column: 1, message: "expected a value" }])).toEqual([{ from: 12, to: 19, severity: "error", message: "expected a value" }]);
  });

  it("saves the text on the revision it read", async () => {
    const calls = backend(() => []);
    const onClose = editor();
    const save = await screen.findByRole("button", { name: "Save" });
    await waitFor(() => expect(save).toBeEnabled());
    fireEvent.click(save);
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(requests(calls, "saveFile")).toEqual([{ kind: "saveFile", file: "leaders", text: "version = 1\n", basedOn: "f1" }]);
  });

  it("blocks Save while Rust reports a problem", async () => {
    const problem = { line: 1, column: 11, message: "expected a value" };
    backend(() => [problem], false);
    const onClose = editor();
    const save = await screen.findByRole("button", { name: "Save" });
    await waitFor(() => expect(save).toBeEnabled());
    fireEvent.click(save);
    expect(await screen.findByRole("alert")).toHaveTextContent("line 1, column 11: expected a value");
    expect(save).toBeDisabled();
    expect(onClose).not.toHaveBeenCalled();
  });

  it("checks the text with Rust as it loads and blocks Save on a problem", async () => {
    const calls = backend(() => [{ line: 1, column: 11, message: "expected a value" }]);
    editor();
    await waitFor(() => expect(requests(calls, "checkFile")).toContainEqual({ kind: "checkFile", file: "leaders", text: "version = 1\n" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("line 1, column 11: expected a value");
    expect(screen.getByRole("button", { name: "Save" })).toBeDisabled();
    expect(requests(calls, "saveFile")).toEqual([]);
  });

  it("offers Reload when a save conflicts with an edit the watcher missed", async () => {
    mockCommands({
      runtime_request: ({ request }) => {
        if (request.kind === "readFile") return { text: "version = 1\n", revision: "f1" };
        if (request.kind === "checkFile") return [];
        throw new Error("The configuration changed outside Nimble. Reload it before saving.");
      },
    });
    editor();
    const save = await screen.findByRole("button", { name: "Save" });
    await waitFor(() => expect(save).toBeEnabled());
    fireEvent.click(save);
    expect(await screen.findByRole("button", { name: "Reload" })).toBeInTheDocument();
  });

  it("offers Reload when the file changes outside Nimble", async () => {
    const calls = backend(() => []);
    editor();
    await screen.findByRole("button", { name: "Save" });
    expect(screen.queryByRole("button", { name: "Reload" })).not.toBeInTheDocument();
    await act(() => emit(CONFIG_CHANGED_EVENT, { revision: "x", file: "settings" }));
    expect(screen.queryByRole("button", { name: "Reload" })).not.toBeInTheDocument();
    await act(() => emit(CONFIG_CHANGED_EVENT, { revision: "x", file: "leaders" }));
    fireEvent.click(await screen.findByRole("button", { name: "Reload" }));
    await waitFor(() => expect(requests(calls, "readFile")).toHaveLength(2));
    await waitFor(() => expect(screen.queryByRole("button", { name: "Reload" })).not.toBeInTheDocument());
  });
});
