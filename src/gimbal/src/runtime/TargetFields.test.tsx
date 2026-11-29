import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { useState } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { mockCommands, type CommandHandlers } from "../test/mockCommands";
import { forgetInstalledApps } from "../workspace/apps";
import type { InstalledApp } from "../workspace/api";
import { AppPicker, AppTile, CommandFields, TargetFields, TrustRow } from "./TargetFields";
import { blankTarget, newShellCommand, type CommandSpec, type Platform, type Target } from "./types";

const APPS: InstalledApp[] = [
  { name: "Figma", app: { kind: "bundleId", id: "com.figma.Desktop" } },
  { name: "Slack", app: { kind: "bundleId", id: "com.tinyspeck.slackmacgap" } },
  { name: "Visual Studio Code", app: { kind: "bundleId", id: "com.microsoft.VSCode" } },
];

/** A backend with these installed apps that trusts nothing until asked. */
function backend(extra: CommandHandlers = {}, apps: InstalledApp[] | Error = APPS) {
  let trusted = false;
  return mockCommands({
    workspace_request: ({ request }) => {
      if (request.kind !== "apps") throw new Error(`Unexpected ${request.kind}`);
      if (apps instanceof Error) throw apps;
      return apps;
    },
    runtime_request: ({ request }) => {
      if (request.kind === "isTrusted") return trusted;
      if (request.kind === "setTrust") {
        trusted = request.trusted;
        return trusted;
      }
      if (request.kind === "pickFolder") return "/Users/me/Projects";
      throw new Error(`Unexpected ${request.kind}`);
    },
    ...extra,
  });
}

function requests(calls: ReturnType<typeof mockCommands>, kind: string) {
  return calls
    .map((call) => (call.payload as { request?: { kind: string } } | undefined)?.request)
    .filter((request) => request?.kind === kind);
}

/** The installed app's button in the picker, once the list has loaded. */
async function appButton(name: string): Promise<HTMLButtonElement> {
  const list = screen.getByRole("list", { name: "Installed apps" });
  const button = (await within(list).findByText(name)).closest("button");
  if (!button) throw new Error(`No button for ${name}`);
  return button;
}

beforeEach(() => {
  forgetInstalledApps();
});

describe("AppTile", () => {
  it("shows the app's initials at the asked size", () => {
    const { container } = render(<AppTile name="Visual Studio Code" size={40} />);
    const tile = container.querySelector<HTMLElement>(".tile");
    expect(tile).toHaveTextContent("VS");
    expect(tile?.style.width).toBe("40px");
    expect(tile?.style.fontSize).toBe("18px");
  });
});

describe("AppPicker", () => {
  it("lists installed apps, filters them and picks one", async () => {
    backend();
    const onPick = vi.fn();
    render(<AppPicker platform="macos" title="Choose an app" onPick={onPick} onClose={() => {}} />);
    expect(screen.getByText("Looking for apps…")).toBeInTheDocument();
    expect(await appButton("Figma")).toBeInTheDocument();
    expect(screen.getByRole("searchbox", { name: "Search apps" })).toHaveAttribute("placeholder", "Search apps on this Mac");

    fireEvent.change(screen.getByRole("searchbox", { name: "Search apps" }), { target: { value: "sla" } });
    expect(within(screen.getByRole("list", { name: "Installed apps" })).queryByText("Figma")).not.toBeInTheDocument();
    fireEvent.click(await appButton("Slack"));
    expect(onPick).toHaveBeenCalledWith("Slack", { kind: "bundleId", id: "com.tinyspeck.slackmacgap" });
  });

  it("says when nothing matches the search", async () => {
    backend();
    render(<AppPicker platform="macos" title="Choose an app" onPick={() => {}} onClose={() => {}} />);
    await appButton("Figma");
    fireEvent.change(screen.getByRole("searchbox", { name: "Search apps" }), { target: { value: "zzz" } });
    expect(screen.getByText("No apps match “zzz”. Try another name, or enter an app ID by hand.")).toBeInTheDocument();
  });

  it("marks apps already in the list as added", async () => {
    backend();
    render(
      <AppPicker platform="macos" title="Choose an app" taken={[{ kind: "bundleId", id: "com.figma.Desktop" }]} onPick={() => {}} onClose={() => {}} />,
    );
    const figma = await appButton("Figma");
    expect(figma).toBeDisabled();
    expect(figma).toHaveTextContent("Added");
    expect(await appButton("Slack")).toBeEnabled();
  });

  it("asks for an ID by hand when the apps cannot be listed, and closes", async () => {
    backend({}, new Error("no apps"));
    const onClose = vi.fn();
    render(<AppPicker platform="linux" title="Pick" onPick={() => {}} onClose={onClose} />);
    expect(await screen.findByText("Gimbal couldn't list the apps here. Enter an app ID by hand.")).toBeInTheDocument();
    expect(screen.getByRole("searchbox", { name: "Search apps" })).toHaveAttribute("placeholder", "Search apps on this computer");
    fireEvent.click(screen.getByRole("button", { name: "Close" }));
    expect(onClose).toHaveBeenCalled();
  });

  it("adds an app entered by hand once it has an ID and a name", async () => {
    backend({}, []);
    const onPick = vi.fn();
    render(<AppPicker platform="windows" title="Pick" onPick={onPick} onClose={() => {}} />);
    const toggle = screen.getByRole("button", { name: "Enter an app ID by hand" });
    expect(toggle).toHaveAttribute("aria-expanded", "false");
    fireEvent.click(toggle);
    expect(toggle).toHaveAttribute("aria-expanded", "true");

    fireEvent.click(screen.getByRole("button", { name: "Add app" }));
    expect(screen.getByRole("alert")).toHaveTextContent("Choose an app, or enter its ID.");

    fireEvent.change(screen.getByLabelText("App ID or the path to its .exe"), { target: { value: "C:\\Tools\\tool.exe" } });
    fireEvent.click(screen.getByRole("button", { name: "Add app" }));
    expect(screen.getByRole("alert")).toHaveTextContent("Give the app a name.");

    fireEvent.change(screen.getByLabelText("Name"), { target: { value: "  Tool  " } });
    fireEvent.click(screen.getByRole("button", { name: "Add app" }));
    expect(onPick).toHaveBeenCalledWith("Tool", { kind: "exe", path: "C:\\Tools\\tool.exe" });

    fireEvent.click(toggle);
    expect(screen.queryByLabelText("Name")).not.toBeInTheDocument();
    await screen.findByText("Gimbal couldn't list the apps here. Enter an app ID by hand.");
  });
});

describe("TrustRow", () => {
  it("reads whether the command is trusted and toggles it", async () => {
    const calls = backend();
    const onTrusted = vi.fn();
    const command = newShellCommand("make dev");
    render(<TrustRow command={command} onTrusted={onTrusted} />);
    const sw = screen.getByRole("switch", { name: "Trust this command" });
    await waitFor(() => expect(onTrusted).toHaveBeenCalledWith(false));
    expect(screen.getByText("Not trusted yet.")).toBeInTheDocument();
    expect(requests(calls, "isTrusted")).toEqual([{ kind: "isTrusted", command }]);

    fireEvent.click(sw);
    expect(await screen.findByText("Trusted.")).toBeInTheDocument();
    expect(sw).toHaveAttribute("aria-checked", "true");
    expect(onTrusted).toHaveBeenLastCalledWith(true);
    expect(requests(calls, "setTrust")).toEqual([{ kind: "setTrust", command, trusted: true }]);

    fireEvent.click(sw);
    expect(await screen.findByText("Not trusted yet.")).toBeInTheDocument();
    expect(requests(calls, "setTrust")).toHaveLength(2);
  });

  it("shows a trusted command as trusted, without a callback", async () => {
    mockCommands({ runtime_request: () => true });
    const { container } = render(<TrustRow command={newShellCommand("ls")} plain />);
    expect(await screen.findByText("Trusted.")).toBeInTheDocument();
    expect(container.querySelector(".trust")).toHaveClass("on", "plain");
  });

  it("falls back to not trusted when the backend fails", async () => {
    let fail = false;
    mockCommands({
      runtime_request: ({ request }) => {
        if (request.kind === "isTrusted") {
          if (fail) throw new Error("broken");
          return true;
        }
        throw new Error("cannot trust");
      },
    });
    const { rerender } = render(<TrustRow command={newShellCommand("ls")} />);
    expect(await screen.findByText("Trusted.")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("switch", { name: "Trust this command" }));
    expect(await screen.findByText("Not trusted yet.")).toBeInTheDocument();

    rerender(<TrustRow command={newShellCommand("pwd")} />);
    fail = true;
    rerender(<TrustRow command={newShellCommand("whoami")} />);
    await act(async () => {});
    expect(screen.getByText("Not trusted yet.")).toBeInTheDocument();
  });

  it("ignores an answer that arrives after it is gone", async () => {
    let answer: (trusted: boolean) => void = () => {};
    mockCommands({ runtime_request: () => new Promise<boolean>((resolve) => (answer = resolve)) });
    const onTrusted = vi.fn();
    const { unmount } = render(<TrustRow command={newShellCommand("ls")} onTrusted={onTrusted} />);
    unmount();
    await act(async () => answer(true));
    expect(onTrusted).not.toHaveBeenCalled();
  });
});

/** TargetFields with its own state, so typing changes what it shows. */
function Editable({ start, platform = "macos", here = true, typeChoice, onChange = () => {} }: {
  start: Target;
  platform?: Platform;
  here?: boolean;
  typeChoice?: boolean;
  onChange?: (target: Target) => void;
}) {
  const [target, setTarget] = useState(start);
  return (
    <TargetFields
      target={target}
      platform={platform}
      here={here}
      typeChoice={typeChoice}
      onChange={(next) => {
        onChange(next);
        setTarget(next);
      }}
    />
  );
}

describe("TargetFields", () => {
  it("switches between target types", () => {
    backend();
    const onChange = vi.fn();
    render(<Editable start={{ type: "unavailable" }} onChange={onChange} />);
    const type = screen.getByRole("combobox", { name: "macOS (this computer)" });
    expect(screen.getAllByRole("option").map((o) => o.textContent)).toEqual(["Not set up", "App", "Folder", "Website", "Command"]);

    fireEvent.change(type, { target: { value: "url" } });
    expect(onChange).toHaveBeenLastCalledWith({ type: "url", url: "" });
    expect(screen.getByText("Enter a full address, such as https://example.com")).toBeInTheDocument();
    fireEvent.change(screen.getByLabelText("Address"), { target: { value: "https://example.com" } });
    expect(onChange).toHaveBeenLastCalledWith({ type: "url", url: "https://example.com" });
    expect(screen.queryByText("Enter a full address, such as https://example.com")).not.toBeInTheDocument();

    fireEvent.change(type, { target: { value: "command" } });
    expect(screen.getByLabelText("Program")).toBeInTheDocument();
    expect(screen.getByText("Enter a command to run.")).toBeInTheDocument();
  });

  it("names the platform on each field when the type is fixed", () => {
    render(<Editable start={{ type: "url", url: "" }} platform="linux" here={false} typeChoice={false} />);
    expect(screen.queryByRole("combobox")).not.toBeInTheDocument();
    expect(screen.getByLabelText("Address on Linux")).toBeInTheDocument();
  });

  it("edits an app ID and picks from the installed apps on this computer", async () => {
    backend();
    const onChange = vi.fn();
    render(<Editable start={blankTarget("app", "macos")} onChange={onChange} />);
    expect(screen.queryByLabelText("Identify by")).not.toBeInTheDocument();
    const id = screen.getByLabelText("Bundle ID");
    expect(id).toHaveAttribute("aria-invalid", "true");
    fireEvent.change(id, { target: { value: "com.apple.Terminal" } });
    expect(onChange).toHaveBeenLastCalledWith({ type: "app", app: { kind: "bundleId", id: "com.apple.Terminal" } });
    expect(id).toHaveAttribute("aria-invalid", "false");

    fireEvent.click(screen.getByRole("button", { name: "Choose from your apps…" }));
    fireEvent.click(await appButton("Figma"));
    expect(onChange).toHaveBeenLastCalledWith({ type: "app", app: { kind: "bundleId", id: "com.figma.Desktop" } });
    expect(screen.getByLabelText("Bundle ID")).toHaveValue("com.figma.Desktop");

    fireEvent.click(screen.getByRole("button", { name: "Choose from your apps…" }));
    fireEvent.click(screen.getByRole("button", { name: "Close" }));
    expect(screen.getByRole("button", { name: "Choose from your apps…" })).toBeInTheDocument();
  });

  it("chooses how a Windows app is identified, keeping the text", () => {
    const onChange = vi.fn();
    render(<Editable start={{ type: "app", app: { kind: "aumid", id: "Microsoft.WindowsTerminal" } }} platform="windows" here={false} onChange={onChange} />);
    expect(screen.queryByRole("button", { name: "Choose from your apps…" })).not.toBeInTheDocument();
    const kind = screen.getByRole("combobox", { name: "Identify by" });
    fireEvent.change(kind, { target: { value: "exe" } });
    expect(onChange).toHaveBeenLastCalledWith({ type: "app", app: { kind: "exe", path: "Microsoft.WindowsTerminal" } });
    fireEvent.change(screen.getByLabelText("Path to the .exe"), { target: { value: "C:\\wt.exe" } });
    expect(onChange).toHaveBeenLastCalledWith({ type: "app", app: { kind: "exe", path: "C:\\wt.exe" } });
    fireEvent.change(kind, { target: { value: "aumid" } });
    expect(onChange).toHaveBeenLastCalledWith({ type: "app", app: { kind: "aumid", id: "C:\\wt.exe" } });
  });

  it("chooses a folder with the system picker on this computer", async () => {
    const calls = backend();
    const onChange = vi.fn();
    render(<Editable start={{ type: "folder", path: "" }} onChange={onChange} />);
    expect(screen.getByText("Choose a folder.")).toBeInTheDocument();
    expect(screen.getByText("It opens in Finder.")).toBeInTheDocument();
    expect(screen.getByLabelText("Folder")).toHaveAttribute("placeholder", "~/Projects");
    fireEvent.click(screen.getByRole("button", { name: "Choose folder…" }));
    await waitFor(() => expect(onChange).toHaveBeenLastCalledWith({ type: "folder", path: "/Users/me/Projects" }));
    expect(requests(calls, "pickFolder")).toEqual([{ kind: "pickFolder" }]);
    fireEvent.change(screen.getByLabelText("Folder"), { target: { value: "/tmp" } });
    expect(onChange).toHaveBeenLastCalledWith({ type: "folder", path: "/tmp" });
  });

  it("keeps the folder when the picker is cancelled or fails", async () => {
    let fail = false;
    const calls = mockCommands({
      runtime_request: () => {
        if (fail) throw new Error("no picker");
        return null;
      },
    });
    const onChange = vi.fn();
    render(<Editable start={{ type: "folder", path: "" }} platform="windows" onChange={onChange} />);
    expect(screen.getByLabelText("Folder")).toHaveAttribute("placeholder", "C:\\Users\\you\\Projects");
    expect(screen.getByText("It opens in File Explorer.")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Choose folder…" }));
    await waitFor(() => expect(calls).toHaveLength(1));
    fail = true;
    fireEvent.click(screen.getByRole("button", { name: "Choose folder…" }));
    await waitFor(() => expect(calls).toHaveLength(2));
    await act(async () => {});
    expect(onChange).not.toHaveBeenCalled();
  });

  it("offers no folder picker for another computer", () => {
    render(<Editable start={{ type: "folder", path: "~/x" }} platform="linux" here={false} typeChoice={false} />);
    expect(screen.getByLabelText("Folder on Linux")).toHaveValue("~/x");
    expect(screen.queryByRole("button", { name: "Choose folder…" })).not.toBeInTheDocument();
    expect(screen.queryByText(/It opens in/)).not.toBeInTheDocument();
  });

  it("edits a command target", async () => {
    backend();
    const onChange = vi.fn();
    render(<Editable start={{ type: "command", command: newShellCommand("") }} onChange={onChange} />);
    fireEvent.change(screen.getByLabelText("Command"), { target: { value: "npm start" } });
    expect(onChange).toHaveBeenLastCalledWith({ type: "command", command: newShellCommand("npm start") });
    await screen.findByText("Not trusted yet.");
  });
});

/** CommandFields with its own state. */
function EditableCommand({ start, onChange }: { start: CommandSpec; onChange: (command: CommandSpec) => void }) {
  const [command, setCommand] = useState(start);
  return (
    <CommandFields
      command={command}
      onChange={(next) => {
        onChange(next);
        setCommand(next);
      }}
    />
  );
}

describe("CommandFields", () => {
  it("edits a shell script, its folder and the advanced limits", async () => {
    backend();
    const onChange = vi.fn();
    render(<EditableCommand start={{ ...newShellCommand("echo hi"), env: [{ name: "A", value: "1" }] }} onChange={onChange} />);
    expect(screen.getByLabelText("Command")).toHaveValue("echo hi");
    expect(screen.queryByText("This command runs a program with its arguments, without a shell.")).not.toBeInTheDocument();

    fireEvent.change(screen.getByLabelText("Run in folder (optional)"), { target: { value: "~/app" } });
    expect(onChange).toHaveBeenLastCalledWith(expect.objectContaining({ cwd: "~/app" }));
    fireEvent.change(screen.getByLabelText("Run in folder (optional)"), { target: { value: "" } });
    expect(onChange).toHaveBeenLastCalledWith(expect.objectContaining({ cwd: null }));

    expect(screen.getByText("Advanced")).toBeInTheDocument();
    const timeout = screen.getByLabelText("Stop it after (seconds)");
    expect(timeout).toHaveValue(60);
    fireEvent.change(timeout, { target: { value: "90" } });
    expect(onChange).toHaveBeenLastCalledWith(expect.objectContaining({ timeoutMs: 90000 }));
    fireEvent.change(timeout, { target: { value: "0" } });
    expect(onChange).toHaveBeenLastCalledWith(expect.objectContaining({ timeoutMs: 1000 }));

    const output = screen.getByLabelText("Output kept (KB)");
    expect(output).toHaveValue(64);
    fireEvent.change(output, { target: { value: "128" } });
    expect(onChange).toHaveBeenLastCalledWith(expect.objectContaining({ maxOutputBytes: 131072 }));
    fireEvent.change(output, { target: { value: "-5" } });
    expect(onChange).toHaveBeenLastCalledWith(expect.objectContaining({ maxOutputBytes: 0 }));

    const env = screen.getByLabelText("Environment, one NAME=value per line");
    expect(env).toHaveValue("A=1");
    fireEvent.change(env, { target: { value: "A=1\n\nTOKEN=a=b\nFLAG" } });
    expect(onChange).toHaveBeenLastCalledWith(
      expect.objectContaining({ env: [{ name: "A", value: "1" }, { name: "TOKEN", value: "a=b" }, { name: "FLAG", value: "" }] }),
    );
    await screen.findByText("Not trusted yet.");
  });

  it("edits a program and its arguments", async () => {
    backend();
    const onChange = vi.fn();
    const start: CommandSpec = { mode: "argv", program: "git", args: ["status"], cwd: null, env: [], timeoutMs: 60000, maxOutputBytes: 65536 };
    render(<EditableCommand start={start} onChange={onChange} />);
    expect(screen.getByText("This command runs a program with its arguments, without a shell.")).toBeInTheDocument();
    fireEvent.change(screen.getByLabelText("Program"), { target: { value: "npm" } });
    expect(onChange).toHaveBeenLastCalledWith(expect.objectContaining({ program: "npm" }));
    const args = screen.getByLabelText("Arguments, one per line");
    expect(args).toHaveValue("status");
    fireEvent.change(args, { target: { value: "run\ndev" } });
    expect(onChange).toHaveBeenLastCalledWith(expect.objectContaining({ args: ["run", "dev"] }));
    fireEvent.change(args, { target: { value: "" } });
    expect(onChange).toHaveBeenLastCalledWith(expect.objectContaining({ args: [] }));
    await screen.findByText("Not trusted yet.");
  });
});
