import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { OpenSettingsContext } from "../app/openSettings";
import { HostContext, type Host } from "../app/platform";
import { ToastProvider } from "../app/toasts";
import { unavailableTargets, type Permissions } from "../runtime/types";
import { mockCommands, type CommandHandlers } from "../test/mockCommands";
import { forgetInstalledApps } from "../workspace/apps";
import type { Profile } from "../workspace/api";
import { ItemSettings, LeaderSettings } from "./Inspector";
import type { Leader, LeaderStatus, MenuItem } from "./types";

const main: Leader = {
  id: "main",
  name: "Main",
  trigger: { key: "MetaRight", mode: "tap", holdMs: 300 },
  helpMode: "delayed",
  helpDelayMs: 2000,
  items: [],
};
const code: Leader = { ...main, id: "code", name: "Code", trigger: { key: "Control+Alt+KeyK", mode: "shortcut", holdMs: 300 } };

const status: LeaderStatus = {
  defaultTrigger: { key: "MetaRight", mode: "tap", holdMs: 300 },
  error: null,
  suggestions: [],
  nativeInput: true,
  portal: { state: "notUsed" },
};

const allowed: Permissions = { accessibility: "allowed", inputMonitoring: "allowed" };

function backend(handlers: CommandHandlers = {}, permissions: Permissions = allowed) {
  return mockCommands({
    runtime_request: ({ request }) => {
      if (request.kind === "permissions") return permissions;
      throw new Error(`Unexpected ${request.kind}`);
    },
    leader_request: () => null,
    ...handlers,
  });
}

type LeaderProps = Parameters<typeof LeaderSettings>[0];

function showLeader(props: Partial<LeaderProps> = {}, host: Host = { platform: "macos", wayland: false }) {
  const onChange = vi.fn();
  const onRemove = vi.fn();
  const openSettings = vi.fn();
  const view = render(
    <HostContext.Provider value={host}>
      <OpenSettingsContext.Provider value={openSettings}>
        <ToastProvider>
          <LeaderSettings leader={main} leaders={[main, code]} status={status} saved onChange={onChange} onRemove={onRemove} {...props} />
        </ToastProvider>
      </OpenSettingsContext.Provider>
    </HostContext.Provider>,
  );
  return { onChange, onRemove, openSettings, ...view };
}

const bigKey = () => screen.getByRole("button", { name: /leader key:|^Listening/ });

async function listen() {
  fireEvent.click(bigKey());
  return screen.findByRole("button", { name: "Listening. Press the key you want. Esc to stop." });
}

describe("LeaderSettings", () => {
  afterEach(() => vi.useRealTimers());

  it("renames the leader and asks for a name when it is empty", () => {
    backend();
    const { onChange, rerender } = showLeader();
    const name = screen.getByLabelText("Leader name");
    expect(name).toHaveValue("Main");
    fireEvent.change(name, { target: { value: "Apps" } });
    expect(onChange).toHaveBeenCalledWith({ ...main, name: "Apps" });
    rerender(
      <HostContext.Provider value={{ platform: "macos", wayland: false }}>
        <LeaderSettings leader={{ ...main, name: " " }} leaders={[main, code]} status={status} saved onChange={onChange} onRemove={() => {}} />
      </HostContext.Provider>,
    );
    expect(screen.getByText("Name this leader.")).toBeInTheDocument();
    expect(screen.getByLabelText("Leader name")).toHaveAttribute("aria-invalid", "true");
  });

  it("edits and clears the optional description", () => {
    backend();
    const { onChange, rerender } = showLeader();
    const description = screen.getByLabelText("Description");
    expect(description).toHaveValue("");
    fireEvent.change(description, { target: { value: "Daily apps and links" } });
    expect(onChange).toHaveBeenLastCalledWith({ ...main, description: "Daily apps and links" });
    rerender(
      <HostContext.Provider value={{ platform: "macos", wayland: false }}>
        <LeaderSettings leader={{ ...main, description: "Daily apps and links" }} leaders={[main, code]} status={status} saved onChange={onChange} onRemove={() => {}} />
      </HostContext.Provider>,
    );
    fireEvent.change(screen.getByLabelText("Description"), { target: { value: "" } });
    expect(onChange).toHaveBeenLastCalledWith(main);
  });

  it("records a tapped key, then stops listening", async () => {
    const calls = backend();
    const { onChange } = showLeader();
    expect(screen.getByText("Tap Right ⌘ anywhere to open this menu.")).toBeInTheDocument();
    const key = await listen();
    expect(calls).toContainEqual({ cmd: "leader_request", payload: { request: { kind: "recordTrigger", enabled: true } } });
    expect(screen.getByText("Press the key you want. Esc to stop.")).toBeInTheDocument();
    expect(key).toHaveTextContent("…");
    // A held key repeating is not a new key.
    fireEvent.keyDown(key, { code: "F12", key: "F12", repeat: true });
    expect(onChange).not.toHaveBeenCalled();
    fireEvent.keyDown(key, { code: "F12", key: "F12" });
    expect(onChange).toHaveBeenCalledWith({ ...main, trigger: { ...main.trigger, key: "F12" } });
    await waitFor(() => expect(calls).toContainEqual({ cmd: "leader_request", payload: { request: { kind: "recordTrigger", enabled: false } } }));
    expect(screen.getByRole("button", { name: /Main leader key: Tap Right ⌘/ })).toBeInTheDocument();
  });

  it("stops listening on Esc and on blur", async () => {
    backend();
    const { onChange } = showLeader();
    fireEvent.keyDown(bigKey(), { code: "KeyA", key: "a" });
    expect(onChange).not.toHaveBeenCalled();

    fireEvent.keyDown(await listen(), { code: "Escape", key: "Escape" });
    expect(bigKey()).toHaveAccessibleName(/Main leader key/);

    fireEvent.blur(await listen());
    expect(bigKey()).toHaveAccessibleName(/Main leader key/);

    expect(onChange).not.toHaveBeenCalled();
  });

  it("stops listening after fifteen seconds", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    backend();
    showLeader();
    await listen();
    await act(async () => {
      await vi.advanceTimersByTimeAsync(15_000);
    });
    expect(bigKey()).toHaveAccessibleName(/Main leader key/);
  });

  it("explains keys Tap and Hold cannot use", async () => {
    backend();
    const { onChange } = showLeader({ status: { ...status, defaultTrigger: null } });
    const key = await listen();
    fireEvent.keyDown(key, { code: "KeyA", key: "a", ctrlKey: true });
    expect(screen.getByRole("alert")).toHaveTextContent("Tap and Hold use one key on its own. Choose Shortcut for a combination.");
    fireEvent.keyDown(key, { code: "KeyA", key: "a" });
    expect(screen.getByRole("alert")).toHaveTextContent("Use Tab, Space, F1 to F19, Right ⌘, Right ⌥ or Right ⌃.");
    fireEvent.keyDown(key, { code: "F24", key: "F24" });
    expect(screen.getByRole("alert")).toHaveTextContent("F24 cannot be captured for Tap or Hold");
    expect(onChange).not.toHaveBeenCalled();
    fireEvent.keyDown(key, { code: "MetaRight", key: "Meta", metaKey: true });
    expect(onChange).toHaveBeenCalledWith(main);
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("records a shortcut with its modifiers on Linux", async () => {
    backend();
    const { onChange } = showLeader({ leader: code }, { platform: "linux", wayland: false });
    expect(screen.getByText("Press Ctrl+Alt+K anywhere to open this menu.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Change shortcut" })).toBeInTheDocument();
    const key = await listen();
    fireEvent.keyDown(key, { code: "ShiftLeft", key: "Shift", shiftKey: true });
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    fireEvent.keyDown(key, { code: "Unidentified", key: "Unidentified" });
    expect(screen.getByRole("alert")).toHaveTextContent("Press the main key of the shortcut while holding any modifiers.");
    fireEvent.keyDown(key, { code: "Space", key: " ", ctrlKey: true, altKey: true });
    expect(onChange).toHaveBeenCalledWith({ ...code, trigger: { ...code.trigger, key: "Control+Alt+Space" } });
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("names the Linux keys Tap and Hold can use", async () => {
    backend();
    showLeader({ leader: { ...main, trigger: { key: "", mode: "hold", holdMs: 300 } } }, { platform: "linux", wayland: false });
    expect(screen.getByText("No key yet. Click the key to record one.")).toBeInTheDocument();
    expect(bigKey()).toHaveTextContent("—");
    fireEvent.click(screen.getByRole("button", { name: "Change key" }));
    const key = await screen.findByRole("button", { name: /^Listening/ });
    fireEvent.keyDown(key, { code: "KeyQ", key: "q" });
    expect(screen.getByRole("alert")).toHaveTextContent("Use Tab, Space, F1 to F24, Right Super, Right Alt, Right Ctrl, Menu, Insert, Pause or Scroll Lock.");
  });

  it("shows why recording could not start", async () => {
    backend({
      leader_request: ({ request }) => {
        if (request.kind === "recordTrigger") throw new Error("The keyboard is busy");
        return null;
      },
    });
    showLeader();
    fireEvent.click(bigKey());
    expect(await screen.findByRole("alert")).toHaveTextContent("The keyboard is busy");
    expect(bigKey()).toHaveAccessibleName(/Main leader key/);
  });

  it("switches between Tap, Hold and Shortcut and sets how long to hold", () => {
    backend();
    const { onChange, rerender } = showLeader();
    const modes = screen.getByRole("radiogroup", { name: "How it opens" });
    expect(within(modes).getByRole("radio", { name: "Tap" })).toHaveAttribute("aria-checked", "true");
    expect(screen.getByText(/Press and release the key on its own/)).toBeInTheDocument();
    fireEvent.click(within(modes).getByRole("radio", { name: "Hold" }));
    expect(onChange).toHaveBeenLastCalledWith({ ...main, trigger: { ...main.trigger, mode: "hold" } });
    // Right ⌘ alone is not a shortcut, so Shortcut starts without a key.
    fireEvent.click(within(modes).getByRole("radio", { name: "Shortcut" }));
    expect(onChange).toHaveBeenLastCalledWith({ ...main, trigger: { ...main.trigger, mode: "shortcut", key: "" } });
    expect(screen.queryByLabelText("Hold for")).not.toBeInTheDocument();

    const held: Leader = { ...main, trigger: { key: "Tab", mode: "hold", holdMs: 350 } };
    rerender(
      <HostContext.Provider value={{ platform: "macos", wayland: false }}>
        <LeaderSettings leader={held} leaders={[held, code]} status={status} saved onChange={onChange} onRemove={() => {}} />
      </HostContext.Provider>,
    );
    expect(screen.getByText("Hold Tab for 0.35 s anywhere to open this menu.")).toBeInTheDocument();
    fireEvent.change(screen.getByLabelText("Hold for"), { target: { value: "500" } });
    expect(onChange).toHaveBeenLastCalledWith({ ...held, trigger: { ...held.trigger, holdMs: 500 } });
    fireEvent.click(screen.getByRole("radio", { name: "Shortcut" }));
    expect(onChange).toHaveBeenLastCalledWith({ ...held, trigger: { ...held.trigger, mode: "shortcut" } });
  });

  it("sets when key hints show", () => {
    backend();
    const { onChange, rerender } = showLeader();
    expect(screen.getByLabelText("Show after")).toHaveValue("2000");
    fireEvent.change(screen.getByLabelText("Show after"), { target: { value: "3000" } });
    expect(onChange).toHaveBeenLastCalledWith({ ...main, helpDelayMs: 3000 });
    fireEvent.click(screen.getByRole("radio", { name: "Always" }));
    expect(onChange).toHaveBeenLastCalledWith({ ...main, helpMode: "always" });
    rerender(
      <HostContext.Provider value={{ platform: "macos", wayland: false }}>
        <LeaderSettings leader={{ ...main, helpMode: "never" }} leaders={[main, code]} status={status} saved onChange={onChange} onRemove={() => {}} />
      </HostContext.Provider>,
    );
    expect(screen.queryByLabelText("Show after")).not.toBeInTheDocument();
  });

  it("tries the saved leader, and says why it cannot try one with edits", async () => {
    const calls = backend();
    const { rerender } = showLeader();
    expect(screen.queryByText("Save Leader Cuts to try your changes.")).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Try it" }));
    await waitFor(() => expect(calls).toContainEqual({ cmd: "leader_request", payload: { request: { kind: "open", leaderId: "main" } } }));

    rerender(
      <HostContext.Provider value={{ platform: "macos", wayland: false }}>
        <LeaderSettings leader={main} leaders={[main, code]} status={status} saved={false} onChange={() => {}} onRemove={() => {}} />
      </HostContext.Provider>,
    );
    expect(screen.getByRole("button", { name: "Try it" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Try it" })).toHaveAttribute("title", "Save Leader Cuts to try this leader.");
    expect(screen.getByText("Save Leader Cuts to try your changes.")).toBeInTheDocument();
  });

  it("shows a toast when Try it fails", async () => {
    backend({
      leader_request: ({ request }) => {
        if (request.kind === "open") throw new Error("The overlay is not ready");
        return null;
      },
    });
    showLeader();
    fireEvent.click(screen.getByRole("button", { name: "Try it" }));
    expect(await screen.findByText(/The overlay is not ready/)).toBeInTheDocument();
  });

  it("removes a leader only after you confirm, and never the only one", () => {
    backend();
    const { onRemove, rerender } = showLeader();
    fireEvent.click(screen.getByRole("button", { name: "Remove leader" }));
    expect(screen.getByText("Remove Main and its menu?")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Keep" }));
    expect(onRemove).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Remove leader" }));
    fireEvent.click(screen.getByRole("button", { name: "Remove" }));
    expect(onRemove).toHaveBeenCalledOnce();

    rerender(
      <HostContext.Provider value={{ platform: "macos", wayland: false }}>
        <LeaderSettings leader={main} leaders={[main]} status={status} saved onChange={() => {}} onRemove={onRemove} />
      </HostContext.Provider>,
    );
    expect(screen.getByText("Your only leader can't be removed.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Remove leader" })).not.toBeInTheDocument();
  });

  it("warns when two leaders share a key or a key cannot be used", () => {
    backend();
    const twin: Leader = { ...code, trigger: main.trigger };
    const { rerender } = showLeader({ leaders: [main, twin] });
    expect(screen.getByText("Another leader also uses Right ⌘. Change one of them.")).toBeInTheDocument();
    expect(bigKey()).toHaveClass("bad");
    const odd: Leader = { ...main, trigger: { key: "KeyA", mode: "tap", holdMs: 300 } };
    rerender(
      <HostContext.Provider value={{ platform: "macos", wayland: false }}>
        <LeaderSettings leader={odd} leaders={[odd, code]} status={status} saved onChange={() => {}} onRemove={() => {}} />
      </HostContext.Provider>,
    );
    expect(screen.getByText(/Tap and Hold work with keys this desktop can capture/)).toBeInTheDocument();
  });

  it("asks for Input Monitoring on macOS and opens Settings at Permissions", async () => {
    const calls = backend({}, { accessibility: "allowed", inputMonitoring: "needed" });
    const { openSettings } = showLeader({ status: { ...status, error: "Nimble could not watch the keyboard." } });
    fireEvent.click(await screen.findByRole("button", { name: "Allow it in Settings" }));
    expect(openSettings).toHaveBeenCalledWith("permissions");
    expect(calls).toContainEqual({ cmd: "runtime_request", payload: { request: { kind: "permissions" } } });
    expect(screen.getByRole("alert")).toHaveTextContent("Nimble could not watch the keyboard.");
  });

  it("disables Tap and Hold without the native backend", () => {
    backend();
    showLeader({ status: { ...status, nativeInput: false, nativeError: "No input device access." } }, { platform: "linux", wayland: false });
    expect(screen.getByRole("radio", { name: "Tap" })).toBeDisabled();
    expect(screen.getByRole("radio", { name: "Hold" })).toHaveAttribute("title", "No input device access.");
    expect(screen.getByText("No input device access. Choose Shortcut to use this leader here.")).toBeInTheDocument();
  });

  it("explains Wayland's shortcuts and a missing portal", () => {
    backend();
    showLeader({ leader: code, leaders: [code], status: { ...status, nativeInput: false, portal: { state: "unavailable", reason: "No portal." } } }, { platform: "linux", wayland: true });
    expect(screen.getByRole("radio", { name: "Tap" })).toHaveAttribute("title", "Wayland can't watch for a tapped or held key");
    expect(screen.getByText(/Tap and Hold need X11/)).toBeInTheDocument();
    expect(screen.getByText(/Your desktop could not register the shortcuts/)).toBeInTheDocument();
  });

  it("records Tab while listening and leaves it to move focus otherwise", async () => {
    backend();
    const outside = vi.fn();
    document.addEventListener("keydown", outside);
    try {
      const { onChange } = showLeader({ leader: { ...main, trigger: { ...main.trigger, mode: "hold" } } }, { platform: "linux", wayland: false });
      // Not listening: Tab is ordinary navigation and reaches the page.
      const tab = fireEvent.keyDown(bigKey(), { code: "Tab", key: "Tab" });
      expect(tab).toBe(true);
      expect(outside).toHaveBeenCalledOnce();
      expect(onChange).not.toHaveBeenCalled();

      // Listening: Tab is the leader key, and neither moves focus nor reaches the page.
      const key = await listen();
      expect(fireEvent.keyDown(key, { code: "Tab", key: "Tab" })).toBe(false);
      expect(outside).toHaveBeenCalledOnce();
      expect(onChange).toHaveBeenCalledWith({ ...main, trigger: { ...main.trigger, mode: "hold", key: "Tab" } });
      // Esc while listening stops recording without closing what holds it.
      fireEvent.keyDown(await listen(), { code: "Escape", key: "Escape" });
      expect(outside).toHaveBeenCalledOnce();
    } finally {
      document.removeEventListener("keydown", outside);
    }
  });

  it("offers Tab and the other native keys in one click for Tap and Hold", () => {
    backend();
    const { onChange, rerender } = showLeader();
    const quick = screen.getByRole("group", { name: "Or choose a key" });
    for (const name of ["Tab", "Space", "F12", "F19", "Right ⌘", "Right ⌥", "Right ⌃"]) {
      expect(within(quick).getByRole("button", { name })).toBeInTheDocument();
    }
    expect(within(quick).queryByRole("button", { name: "F20" })).not.toBeInTheDocument();
    expect(within(quick).getByRole("button", { name: "Right ⌘" })).toHaveAttribute("aria-pressed", "true");
    fireEvent.click(within(quick).getByRole("button", { name: "Tab" }));
    expect(onChange).toHaveBeenLastCalledWith({ ...main, trigger: { ...main.trigger, key: "Tab" } });

    // A shortcut records a combination instead.
    rerender(
      <HostContext.Provider value={{ platform: "linux", wayland: false }}>
        <LeaderSettings leader={code} leaders={[main, code]} status={status} saved onChange={onChange} />
      </HostContext.Provider>,
    );
    expect(screen.queryByRole("group", { name: "Or choose a key" })).not.toBeInTheDocument();
    // A leader being added has nothing to remove yet.
    expect(screen.queryByRole("button", { name: "Remove leader" })).not.toBeInTheDocument();
    expect(screen.queryByText("Your only leader can't be removed.")).not.toBeInTheDocument();

    rerender(
      <HostContext.Provider value={{ platform: "linux", wayland: false }}>
        <LeaderSettings leader={main} leaders={[main, code]} status={status} saved onChange={onChange} />
      </HostContext.Provider>,
    );
    const x11Keys = within(screen.getByRole("group", { name: "Or choose a key" }));
    for (const name of ["Tab", "Space", "Right Super", "Right Ctrl", "Right Alt", "Menu", "Insert", "Pause", "Scroll Lock", "F24"]) {
      expect(x11Keys.getByRole("button", { name })).toBeInTheDocument();
    }
  });

  it("records Right Alt on Windows and explains AltGr", async () => {
    backend();
    const rightAlt = { ...main, trigger: { ...main.trigger, key: "AltRight" } };
    const { onChange } = showLeader({ leader: rightAlt }, { platform: "windows", wayland: false });
    expect(screen.getByText(/can take away AltGr/)).toBeInTheDocument();
    const key = await listen();
    fireEvent.keyDown(key, { code: "AltRight", key: "AltGraph", ctrlKey: true, altKey: true });
    expect(onChange).toHaveBeenCalledWith(rightAlt);
  });

  it("filters and rejects the key already used as Hyper", async () => {
    backend();
    const hyper = { supported: true, enabled: true, key: "rightCommand" as const, active: true, error: null };
    const { onChange } = showLeader({ status: { ...status, hyper } }, { platform: "windows", wayland: false });
    const quick = within(screen.getByRole("group", { name: "Or choose a key" }));
    expect(quick.queryByRole("button", { name: "Right Win" })).not.toBeInTheDocument();
    const key = await listen();
    fireEvent.keyDown(key, { code: "MetaRight", key: "Meta", metaKey: true });
    expect(screen.getByRole("alert")).toHaveTextContent("Right Win is reserved for Hyper.");
    expect(onChange).not.toHaveBeenCalled();
  });

  it("offers Caps Lock for Tap once Caps Lock as Hyper is on", () => {
    backend();
    const hyper = { supported: true, enabled: true, active: true, error: null };
    const { onChange } = showLeader({ status: { ...status, hyper } });
    const quick = screen.getByRole("group", { name: "Or choose a key" });
    fireEvent.click(within(quick).getByRole("button", { name: "⇪ Caps Lock" }));
    expect(onChange).toHaveBeenLastCalledWith({ ...main, trigger: { ...main.trigger, key: "CapsLock" } });
    expect(screen.queryByRole("switch", { name: /Caps Lock/ })).not.toBeInTheDocument();
  });

  it("offers no native keys where Tap and Hold can't work, such as Wayland", () => {
    backend();
    showLeader({ status: { ...status, nativeInput: false } }, { platform: "linux", wayland: true });
    expect(screen.queryByRole("group", { name: "Or choose a key" })).not.toBeInTheDocument();
    expect(screen.getByRole("radio", { name: "Shortcut" })).toBeEnabled();
  });

  it("focuses the control the dialogue asks for", () => {
    backend();
    const { rerender } = showLeader({ autoFocus: "key" });
    expect(bigKey()).toHaveAttribute("data-autofocus", "true");
    expect(screen.getByLabelText("Leader name")).not.toHaveAttribute("data-autofocus");
    rerender(
      <HostContext.Provider value={{ platform: "macos", wayland: false }}>
        <LeaderSettings leader={main} leaders={[main, code]} status={status} saved autoFocus="name" onChange={() => {}} />
      </HostContext.Provider>,
    );
    expect(screen.getByLabelText("Leader name")).toHaveAttribute("data-autofocus", "true");
  });

  it("warns that apps running as administrator may ignore keys", () => {
    backend();
    showLeader({ status: null }, { platform: "windows", wayland: false });
    expect(screen.getByText("Apps running as administrator may ignore keys Nimble passes back.")).toBeInTheDocument();
    expect(screen.getByText(/Tap and Hold aren't available on this desktop\. Choose Shortcut/)).toBeInTheDocument();
  });
});

const slack: MenuItem = {
  type: "action",
  key: "a",
  action: { id: "slack", label: "Slack", targets: { ...unavailableTargets(), linux: { type: "url", url: "https://slack.com" } } },
};
const desk: MenuItem = { type: "workspace", key: "d", label: "Launch workspace", profileId: "", mode: "activate" };
const tools: MenuItem = { type: "submenu", key: "m", label: "Tools", items: [slack] };
const owner: Leader = { ...code, items: [slack, desk, tools] };
const profiles: Profile[] = [
  { id: "desk", name: "Desk", items: [] },
  { id: "write", name: "Writing", items: [], layouts: [{ platform: "linux", displays: ["d"], placements: [{ id: "p", itemId: "i", title: "t", displayId: "d", rect: { x: 0, y: 0, width: 1, height: 1 } }] }] },
];

type ItemProps = Parameters<typeof ItemSettings>[0];

function showItem(props: Partial<ItemProps> = {}, host: Host = { platform: "linux", wayland: false }) {
  const onChange = vi.fn();
  const onDelete = vi.fn();
  const onOpen = vi.fn();
  const view = render(
    <HostContext.Provider value={host}>
      <ItemSettings item={slack} path={["a"]} leader={owner} siblings={owner.items} profiles={profiles} onChange={onChange} onDelete={onDelete} onOpen={onOpen} {...props} />
    </HostContext.Provider>,
  );
  return { onChange, onDelete, onOpen, ...view };
}

describe("ItemSettings", () => {
  it("uses installed names for a picker choice and a typed local ID", async () => {
    forgetInstalledApps();
    const app = { kind: "desktopId", id: "com.example.Password" } as const;
    mockCommands({ workspace_request: () => [{ name: "1Password", app }] });
    const item: MenuItem = { ...slack, action: { ...slack.action, label: "Open app", targets: { ...unavailableTargets(), linux: { type: "app", app: { kind: "desktopId", id: "" } } } } };
    const { onChange } = showItem({ item });
    fireEvent.click(screen.getByRole("button", { name: /Choose from your apps/ }));
    fireEvent.click(await screen.findByRole("button", { name: "1Password" }));
    fireEvent.change(screen.getByLabelText("Desktop entry ID on Linux (this computer)"), { target: { value: app.id } });
    expect(onChange.mock.calls).toHaveLength(2);
    for (const [next] of onChange.mock.calls) expect(next).toMatchObject({ autoLabel: true, action: { label: "1Password" } });
    forgetInstalledApps();
  });

  it.each([
    [undefined, "Open website", "next.example", true],
    [undefined, "My site", "My site", false],
    [undefined, "Open app", "next.example", true],
    [undefined, "New menu", "next.example", true],
    [false, "Open website", "Open website", false],
    [true, "prior.example", "next.example", true],
  ] as const)("preserves ownership %s of %s across reload until a local edit", (autoLabel, label, expected, follows) => {
    const persisted = JSON.stringify({ ...slack, autoLabel, action: { ...slack.action, label } });
    const { onChange } = showItem({ item: JSON.parse(persisted) as MenuItem });
    expect(screen.getByLabelText("Label")).toHaveValue(label);
    expect(onChange).not.toHaveBeenCalled();
    fireEvent.change(screen.getByLabelText("Address on Linux (this computer)"), { target: { value: "https://next.example/?secret" } });
    expect(onChange.mock.lastCall?.[0]).toMatchObject({ autoLabel: follows, action: { label: expected } });
    fireEvent.change(screen.getByLabelText("Does"), { target: { value: "menu" } });
    expect(onChange.mock.lastCall?.[0]).toMatchObject({ autoLabel: follows, label: follows ? "New menu" : label });
  });

  it("records a new key and refuses the reserved ones", () => {
    const { onChange } = showItem();
    const key = screen.getByRole("button", { name: "Key a. Click, then press a new key." });
    fireEvent.keyDown(key, { key: "z" });
    expect(onChange).not.toHaveBeenCalled();
    fireEvent.click(key);
    const listening = screen.getByRole("button", { name: "Listening. Press the key you want. Esc to stop." });
    expect(screen.getByText("Press the key you want. Esc to stop.")).toBeInTheDocument();
    fireEvent.keyDown(listening, { key: "Shift" });
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    fireEvent.keyDown(listening, { key: "?" });
    expect(screen.getByRole("alert")).toHaveTextContent("Use a letter, number, symbol, F key, arrow or numpad key. Esc, ⌫ and ? are kept for every menu.");
    fireEvent.keyDown(listening, { key: "Backspace" });
    expect(screen.getByRole("alert")).toBeInTheDocument();
    fireEvent.keyDown(listening, { key: "Dead" });
    expect(screen.getByRole("alert")).toBeInTheDocument();
    fireEvent.keyDown(listening, { key: "z" });
    expect(onChange).toHaveBeenCalledWith({ ...slack, key: "z" });
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("records named keys, and a numpad digit apart from the top row", () => {
    const { onChange } = showItem();
    const record = (event: { key: string; code?: string }) => {
      fireEvent.click(screen.getByRole("button", { name: /^Key a/ }));
      fireEvent.keyDown(screen.getByRole("button", { name: /^Listening/ }), event);
    };
    record({ key: "F5", code: "F5" });
    record({ key: "Tab", code: "Tab" });
    record({ key: " ", code: "Space" });
    record({ key: "ArrowUp", code: "ArrowUp" });
    record({ key: "5", code: "Numpad5" });
    record({ key: "5", code: "Digit5" });
    record({ key: "!", code: "Digit1" });
    expect(onChange.mock.calls.map(([item]) => (item as MenuItem).key)).toEqual(["F5", "Tab", "Space", "ArrowUp", "Numpad5", "5", "!"]);
  });

  it("names a named key for screen readers and prints it short", () => {
    showItem({ item: { ...slack, key: "PageUp" } }, { platform: "macos", wayland: false });
    expect(screen.getByRole("button", { name: "Key Page Up. Click, then press a new key." })).toHaveTextContent("⇞");
    expect(screen.getByLabelText("Key path")).toHaveTextContent("a");
  });

  it("stops recording on Esc and on blur", () => {
    const { onChange } = showItem();
    fireEvent.click(screen.getByRole("button", { name: /^Key a/ }));
    fireEvent.keyDown(screen.getByRole("button", { name: /^Listening/ }), { key: "Escape" });
    expect(screen.getByRole("button", { name: /^Key a/ })).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: /^Key a/ }));
    fireEvent.blur(screen.getByRole("button", { name: /^Listening/ }));
    expect(screen.getByRole("button", { name: /^Key a/ })).toBeInTheDocument();
    expect(onChange).not.toHaveBeenCalled();
  });

  it("marks a key another item in the menu uses", () => {
    showItem({ siblings: [slack, { ...desk, key: "a" }] });
    expect(screen.getByRole("alert")).toHaveTextContent("Another item in this menu uses “a”. Pick a different key.");
    expect(screen.getByRole("button", { name: /^Key a/ })).toHaveClass("bad");
  });

  it("edits an action's label and its target on this computer", () => {
    const { onChange } = showItem();
    fireEvent.change(screen.getByLabelText("Label"), { target: { value: "Chat" } });
    expect(onChange).toHaveBeenLastCalledWith({ ...slack, autoLabel: false, action: { ...slack.action, label: "Chat" } });
    fireEvent.change(screen.getByLabelText("Address on Linux (this computer)"), { target: { value: "https://chat.example" } });
    expect(onChange).toHaveBeenLastCalledWith({ ...slack, autoLabel: false, action: { ...slack.action, targets: { ...slack.action.targets, linux: { type: "url", url: "https://chat.example" } } } });
    expect(screen.queryByLabelText("macOS")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Other computers/ })).not.toBeInTheDocument();
  });

  it("shows the fields for a key that is only set up on another computer", () => {
    const { onChange } = showItem({
      item: { ...slack, action: { ...slack.action, targets: { ...unavailableTargets(), macos: { type: "url", url: "https://slack.com" } } } },
    });
    expect(screen.getByLabelText("Does")).toHaveValue("url");
    fireEvent.change(screen.getByLabelText("Address on Linux (this computer)"), { target: { value: "https://chat.example" } });
    expect(onChange.mock.lastCall?.[0].action.targets).toMatchObject({
      macos: { type: "url", url: "https://slack.com" },
      linux: { type: "url", url: "https://chat.example" },
    });
  });

  it("converts the item when Does changes", () => {
    const { onChange } = showItem();
    const does = screen.getByLabelText("Does");
    expect(does).toHaveValue("url");
    fireEvent.change(does, { target: { value: "menu" } });
    expect(onChange).toHaveBeenLastCalledWith({ type: "submenu", key: "a", autoLabel: false, label: "Slack", items: [] });
  });

  it("renames an auto-labelled workspace item when Does switches between launch and rearrange", () => {
    const launchWrite: MenuItem = { type: "workspace", key: "w", autoLabel: true, label: "Launch Writing", profileId: "write", mode: "activate" };
    const rearrangeWrite: MenuItem = { ...launchWrite, mode: "restore", label: "Rearrange Writing" };
    const { onChange, rerender } = showItem({ item: launchWrite, path: ["w"] });
    fireEvent.change(screen.getByLabelText("Does"), { target: { value: "rearrange" } });
    expect(onChange).toHaveBeenLastCalledWith(rearrangeWrite);

    rerender(
      <HostContext.Provider value={{ platform: "linux", wayland: false }}>
        <ItemSettings item={rearrangeWrite} path={["w"]} leader={owner} siblings={owner.items} profiles={profiles} onChange={onChange} onDelete={() => {}} onOpen={() => {}} />
      </HostContext.Provider>,
    );
    fireEvent.change(screen.getByLabelText("Does"), { target: { value: "launch" } });
    expect(onChange).toHaveBeenLastCalledWith(launchWrite);

    const unassigned: MenuItem = { ...desk, autoLabel: true };
    rerender(
      <HostContext.Provider value={{ platform: "linux", wayland: false }}>
        <ItemSettings item={unassigned} path={["d"]} leader={owner} siblings={owner.items} profiles={profiles} onChange={onChange} onDelete={() => {}} onOpen={() => {}} />
      </HostContext.Provider>,
    );
    fireEvent.change(screen.getByLabelText("Does"), { target: { value: "rearrange" } });
    expect(onChange).toHaveBeenLastCalledWith({ ...unassigned, mode: "restore", label: "Rearrange windows" });

    const custom: MenuItem = { ...launchWrite, autoLabel: false, label: "Focus" };
    rerender(
      <HostContext.Provider value={{ platform: "linux", wayland: false }}>
        <ItemSettings item={custom} path={["w"]} leader={owner} siblings={owner.items} profiles={profiles} onChange={onChange} onDelete={() => {}} onOpen={() => {}} />
      </HostContext.Provider>,
    );
    fireEvent.change(screen.getByLabelText("Does"), { target: { value: "rearrange" } });
    expect(onChange).toHaveBeenLastCalledWith({ ...custom, mode: "restore" });
  });

  it("hands a cleared label back to automatic naming", () => {
    const { onChange, rerender } = showItem({ item: { ...slack, autoLabel: false } });
    fireEvent.change(screen.getByLabelText("Label"), { target: { value: " " } });
    const cleared = onChange.mock.lastCall?.[0] as MenuItem;
    expect(cleared).toMatchObject({ autoLabel: true, action: { label: " " } });
    const show = (item: MenuItem) =>
      rerender(
        <HostContext.Provider value={{ platform: "linux", wayland: false }}>
          <ItemSettings item={item} path={["a"]} leader={owner} siblings={owner.items} profiles={profiles} onChange={onChange} onDelete={() => {}} onOpen={() => {}} />
        </HostContext.Provider>,
      );
    show(cleared);
    fireEvent.change(screen.getByLabelText("Address on Linux (this computer)"), { target: { value: "https://chat.example/x" } });
    expect(onChange.mock.lastCall?.[0]).toMatchObject({ autoLabel: true, action: { label: "chat.example" } });

    // A blank label saved as the user's own still follows the next pick.
    show({ ...desk, autoLabel: false, label: "" });
    fireEvent.change(screen.getByLabelText("Bench"), { target: { value: "write" } });
    expect(onChange).toHaveBeenLastCalledWith({ ...desk, autoLabel: true, profileId: "write", label: "Launch Writing" });
  });

  it("chooses a bench and names the item after it", () => {
    const { onChange, rerender } = showItem({ item: desk, path: ["d"] });
    const select = screen.getByLabelText("Bench");
    expect(select).toHaveValue("");
    expect(within(select).getByRole("option", { name: "Choose a bench…" })).toBeInTheDocument();
    fireEvent.change(select, { target: { value: "write" } });
    expect(onChange).toHaveBeenLastCalledWith({ ...desk, autoLabel: true, profileId: "write", label: "Launch Writing" });

    // A label the user wrote stays.
    const named: MenuItem = { ...desk, label: "Focus", profileId: "desk" };
    rerender(
      <HostContext.Provider value={{ platform: "linux", wayland: false }}>
        <ItemSettings item={named} path={["d"]} leader={owner} siblings={owner.items} profiles={profiles} onChange={onChange} onDelete={() => {}} onOpen={() => {}} />
      </HostContext.Provider>,
    );
    fireEvent.change(screen.getByLabelText("Bench"), { target: { value: "write" } });
    expect(onChange).toHaveBeenLastCalledWith({ ...named, autoLabel: false, profileId: "write" });
    fireEvent.change(screen.getByLabelText("Label"), { target: { value: "Deep work" } });
    expect(onChange).toHaveBeenLastCalledWith({ ...named, autoLabel: false, label: "Deep work" });
  });

  it("supports Switch bench, Previous bench and Reapply bench items", () => {
    const switchItem: MenuItem = { type: "workspace", autoLabel: true, key: "s", label: "Switch Desk", profileId: "desk", mode: "switch" };
    const { rerender } = showItem({ item: switchItem, path: ["s"] });
    expect(screen.getByText("Opens missing apps and keeps open windows in place.")).toBeInTheDocument();
    expect(screen.getByLabelText("Bench")).toHaveValue("desk");

    const back: MenuItem = { type: "bench", autoLabel: true, key: "p", label: "Previous bench", run: "back" };
    rerender(
      <HostContext.Provider value={{ platform: "linux", wayland: false }}>
        <ItemSettings item={back} path={["p"]} leader={owner} siblings={owner.items} profiles={profiles} onChange={vi.fn()} onDelete={() => {}} onOpen={() => {}} />
      </HostContext.Provider>,
    );
    expect(screen.queryByLabelText("Bench")).not.toBeInTheDocument();
    expect(screen.getByText(/switches back/i)).toBeInTheDocument();

    const reapply: MenuItem = { type: "bench", autoLabel: true, key: "y", label: "Reapply bench", run: "reapply" };
    rerender(
      <HostContext.Provider value={{ platform: "linux", wayland: false }}>
        <ItemSettings item={reapply} path={["y"]} leader={owner} siblings={owner.items} profiles={profiles} onChange={vi.fn()} onDelete={() => {}} onOpen={() => {}} />
      </HostContext.Provider>,
    );
    expect(screen.queryByLabelText("Bench")).not.toBeInTheDocument();
    expect(screen.getByText(/current bench/i)).toBeInTheDocument();
  });

  it("renames a rearrange item that followed its old bench, and flags benches without a layout", () => {
    const item: MenuItem = { type: "workspace", autoLabel: true, key: "r", label: "Rearrange Desk", profileId: "desk", mode: "restore" };
    const { onChange } = showItem({ item, path: ["r"] }, { platform: "linux", wayland: true });
    expect(screen.getByRole("option", { name: "Desk (no layout)" })).toBeInTheDocument();
    expect(screen.getByRole("option", { name: "Writing" })).toBeInTheDocument();
    expect(screen.getByText("Moves windows that are already open. Nothing new opens.")).toBeInTheDocument();
    expect(screen.getByText("On Wayland this runs the bench's compositor command.")).toBeInTheDocument();
    fireEvent.change(screen.getByLabelText("Bench"), { target: { value: "write" } });
    expect(onChange).toHaveBeenLastCalledWith({ ...item, profileId: "write", label: "Rearrange Writing" });
  });

  it("says when a bench is missing or none exist", () => {
    const lost: MenuItem = { ...desk, profileId: "gone" };
    showItem({ item: lost, path: ["d"], profiles: [] });
    expect(screen.getByLabelText("Bench")).toHaveValue("");
    expect(screen.getByRole("option", { name: "Missing bench" })).toBeInTheDocument();
    expect(screen.getByText("Make a bench first, then choose it here.")).toBeInTheDocument();
  });

  it("opens a menu and deletes it with its items after you confirm", () => {
    const { onOpen, onDelete } = showItem({ item: tools, path: ["m"] });
    expect(screen.getByText("Holds 1 item.")).toBeInTheDocument();
    fireEvent.change(screen.getByLabelText("Label"), { target: { value: "Kit" } });
    fireEvent.click(screen.getByRole("button", { name: "Open menu" }));
    expect(onOpen).toHaveBeenCalledOnce();
    expect(screen.getByLabelText("Key path")).toHaveTextContent("Ctrl+Alt+Km");

    fireEvent.click(screen.getByRole("button", { name: "Delete" }));
    fireEvent.click(screen.getByRole("button", { name: "Keep" }));
    expect(onDelete).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Delete" }));
    fireEvent.click(screen.getByRole("button", { name: "Delete with 1 item" }));
    expect(onDelete).toHaveBeenCalledOnce();
  });

  it("counts a menu's items and deletes a plain item", () => {
    const { onDelete } = showItem({ item: { ...tools, items: [slack, desk] }, path: ["m"], leader: { ...owner, trigger: { ...owner.trigger, key: "" } } });
    expect(screen.getByText("Holds 2 items.")).toBeInTheDocument();
    expect(screen.getByLabelText("Key path")).toHaveTextContent("—m");
    fireEvent.click(screen.getByRole("button", { name: "Delete" }));
    fireEvent.click(screen.getByRole("button", { name: "Delete with 2 items" }));
    expect(onDelete).toHaveBeenCalledOnce();
  });

  it("deletes an empty menu without counting", () => {
    const { onDelete } = showItem({ item: { ...tools, items: [] }, path: ["m"] });
    expect(screen.getByText("Holds 0 items.")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Delete" }));
    fireEvent.click(screen.getByRole("button", { name: "Delete" }));
    expect(onDelete).toHaveBeenCalledOnce();
  });
});
