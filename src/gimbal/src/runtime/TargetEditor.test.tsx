import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { useState } from "react";
import { describe, expect, it } from "vitest";
import { mockCommands } from "../test/mockCommands";
import TargetEditor from "./TargetEditor";
import { blankTarget, targetProblem, unavailableTargets, type CommandSpec, type PlatformTargets } from "./types";

function Harness({ onValue }: { onValue?: (v: PlatformTargets) => void }) {
  const [value, setValue] = useState(unavailableTargets());
  return (
    <TargetEditor
      value={value}
      onChange={(v) => {
        setValue(v);
        onValue?.(v);
      }}
    />
  );
}

describe("TargetEditor", () => {
  it("keeps a separate target per platform", () => {
    let last = unavailableTargets();
    render(<Harness onValue={(v) => (last = v)} />);
    fireEvent.change(screen.getByLabelText("Type"), { target: { value: "url" } });
    fireEvent.change(screen.getByLabelText("URL"), { target: { value: "raycast://x?arguments=%7B%7D" } });
    fireEvent.click(screen.getByRole("tab", { name: "Linux" }));
    expect(screen.getByLabelText("Type")).toHaveValue("unavailable");
    expect(last.macos).toEqual({ type: "url", url: "raycast://x?arguments=%7B%7D" });
    expect(last.linux).toEqual({ type: "unavailable" });
  });

  it("explains a target that cannot be saved", () => {
    render(<Harness />);
    fireEvent.change(screen.getByLabelText("Type"), { target: { value: "url" } });
    expect(screen.getByText(/Enter a full URL/)).toBeInTheDocument();
  });

  it("offers each platform's app IDs", () => {
    render(<Harness />);
    fireEvent.click(screen.getByRole("tab", { name: "Windows" }));
    fireEvent.change(screen.getByLabelText("Type"), { target: { value: "app" } });
    fireEvent.change(screen.getByLabelText("Identify by"), { target: { value: "aumid" } });
    expect(screen.getByLabelText("App User Model ID")).toBeInTheDocument();
  });

  it("asks the backend before trusting a command", async () => {
    const calls = mockCommands({
      runtime_request: ({ request }) => (request.kind === "setTrust" ? request.trusted : false),
    });
    render(<Harness />);
    fireEvent.change(screen.getByLabelText("Type"), { target: { value: "command" } });
    fireEvent.change(screen.getByLabelText("Program"), { target: { value: "git" } });
    fireEvent.change(screen.getByLabelText("Arguments, one per line"), { target: { value: "status\n-s" } });
    fireEvent.change(screen.getByLabelText("Environment, one NAME=value per line"), { target: { value: "A=1\nB" } });
    const trust = screen.getByRole("checkbox", { name: "Trust this command" });
    await waitFor(() => expect(trust).not.toBeChecked());
    fireEvent.click(trust);
    await waitFor(() => expect(trust).toBeChecked());
    const sent = calls.find((c) => (c.payload as { request: { kind: string } }).request.kind === "setTrust");
    expect(sent?.payload).toMatchObject({
      request: { command: { mode: "argv", program: "git", args: ["status", "-s"], env: [{ name: "A", value: "1" }, { name: "B", value: "" }] } },
    });
  });

  it("lets several environment variables be typed line by line", () => {
    mockCommands({ runtime_request: () => false });
    let last = unavailableTargets();
    render(<Harness onValue={(v) => (last = v)} />);
    fireEvent.change(screen.getByLabelText("Type"), { target: { value: "command" } });
    const env = screen.getByLabelText("Environment, one NAME=value per line");
    fireEvent.change(env, { target: { value: "A=1\n" } });
    expect(env).toHaveValue("A=1\n");
    fireEvent.change(env, { target: { value: "A=1\nB=2" } });
    expect(last.macos).toMatchObject({ command: { env: [{ name: "A", value: "1" }, { name: "B", value: "2" }] } });
  });

  it("shows each command's own environment when the edited command changes", () => {
    mockCommands({ runtime_request: () => false });
    const withEnv = (env: { name: string; value: string }[]): PlatformTargets => ({
      ...unavailableTargets(),
      macos: { type: "command", command: { mode: "argv", program: "x", args: [], cwd: null, env, timeoutMs: 1000, maxOutputBytes: 64 } },
    });
    const a = withEnv([{ name: "FOO", value: "1" }]);
    const b = withEnv([]);
    const { rerender } = render(<TargetEditor value={a} onChange={() => {}} />);
    const box = () => screen.getByLabelText("Environment, one NAME=value per line");
    expect(box()).toHaveValue("FOO=1");
    rerender(<TargetEditor value={b} onChange={() => {}} />);
    expect(box()).toHaveValue("");
    rerender(<TargetEditor value={a} onChange={() => {}} />);
    expect(box()).toHaveValue("FOO=1");
  });

  it("switches commands to shell mode", () => {
    mockCommands({ runtime_request: () => false });
    render(<Harness />);
    fireEvent.change(screen.getByLabelText("Type"), { target: { value: "command" } });
    fireEvent.change(screen.getByLabelText("Run as"), { target: { value: "shell" } });
    fireEvent.change(screen.getByLabelText("Script"), { target: { value: "echo hi" } });
    fireEvent.change(screen.getByLabelText("Working folder"), { target: { value: "/tmp" } });
    fireEvent.change(screen.getByLabelText("Timeout (ms)"), { target: { value: "0" } });
    expect(screen.getByText(/Set a timeout/)).toBeInTheDocument();
  });
});

describe("targetProblem", () => {
  it("mirrors the Rust checks", () => {
    expect(targetProblem(blankTarget("folder", "linux"), "linux")).toMatch(/folder/);
    expect(targetProblem({ type: "folder", path: "/home" }, "linux")).toBeNull();
    expect(targetProblem({ type: "app", app: { kind: "bundleId", id: "x" } }, "linux")).toMatch(/does not work/);
    expect(targetProblem(blankTarget("app", "macos"), "macos")).toMatch(/app's ID/);
    expect(targetProblem(blankTarget("command", "linux"), "linux")).toMatch(/command/);
    const ls: CommandSpec = { mode: "argv", program: "ls", args: [], cwd: null, env: [], timeoutMs: 1000, maxOutputBytes: 64 };
    expect(targetProblem({ type: "command", command: { ...ls, maxOutputBytes: 2e6 } }, "linux")).toMatch(/MiB/);
    expect(targetProblem({ type: "command", command: { ...ls, env: [{ name: "", value: "" }] } }, "linux")).toMatch(/Environment/);
  });
});
