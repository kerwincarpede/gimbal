import { emit } from "@tauri-apps/api/event";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";
import { LeadersContext, type Leaders } from "../leader/useLeaders";
import { WorkspacesContext, type SaveState } from "../workspace/useWorkspaces";
import type { LeaderConfig, LeaderStatus, PortalStatus } from "../leader/types";
import { CONFIG_CHANGED_EVENT, type RuntimeRequest, type RuntimeResults } from "../runtime/api";
import type { ConfigSnapshot, Permissions, Platform } from "../runtime/types";
import { mockCommands, type CommandCall } from "../test/mockCommands";
import type { SettingsSection } from "./openSettings";
import { HostContext } from "./platform";
import Settings from "./Settings";
import { ToastProvider } from "./toasts";
import type { Updates } from "./useUpdates";
import type { Theme } from "./theme";
import type { TextSize } from "./useTextSize";

const SNAPSHOT: ConfigSnapshot = { folder: "/home/me/.config/nimble", revision: "r1", document: { version: 1, namespaces: {} }, recoveredFrom: null };

interface Backend {
  permissions?: Permissions | (() => Permissions);
  startAtLogin?: boolean;
  resumeAtLogin?: boolean;
  setStartAtLogin?: (enabled: boolean) => boolean;
  tray?: boolean;
  quit?: () => null;
  chooseFolder?: () => ConfigSnapshot | null;
  importConfig?: () => ConfigSnapshot | null;
  exported?: () => boolean;
  revealFolder?: () => null;
  vscode?: boolean;
  openFolderInVsCode?: () => null;
  revealLogsFolder?: () => null;
  load?: () => ConfigSnapshot;
  files?: () => RuntimeResults["files"];
  renameBenchFile?: () => { revision: string };
  loginReason?: string;
}

const FILES = ["leaders", "workspaces", "tiling", "settings"].map((name) => ({ name: `${name}.toml`, path: `/home/me/.config/nimble/${name}.toml`, exists: name !== "tiling", linked: false, canRename: false }));

function backend(options: Backend = {}): CommandCall[] {
  return mockCommands({
    app_info: () => ({ name: "Nimble", version: "0.4.0" }),
    live_workspace_request: ({ request }) => {
      if (request.kind !== "status") throw new Error(`Unexpected ${request.kind}`);
      return { ownership: "disabled", displays: [], loginManagementReason: options.loginReason };
    },
    runtime_request: ({ request }) => {
      switch (request.kind) {
        case "permissions": {
          const p = options.permissions ?? { accessibility: "notNeeded", inputMonitoring: "notNeeded" };
          return typeof p === "function" ? p() : p;
        }
        case "startAtLogin":
          return options.startAtLogin ?? false;
        case "setStartAtLogin":
          return options.setStartAtLogin ? options.setStartAtLogin(request.enabled) : request.enabled;
        case "resumeWindowManagementAtLogin":
          return options.resumeAtLogin ?? false;
        case "setResumeWindowManagementAtLogin":
          return request.enabled;
        case "background":
          return { tray: options.tray ?? true };
        case "quit":
          return options.quit ? options.quit() : null;
        case "openPermission":
          return null;
        case "load":
          return options.load ? options.load() : SNAPSHOT;
        case "chooseFolder":
          return options.chooseFolder ? options.chooseFolder() : null;
        case "import":
        case "importFolder":
          return options.importConfig ? options.importConfig() : null;
        case "files":
          return options.files?.() ?? FILES;
        case "renameBenchFile":
          return options.renameBenchFile?.() ?? { revision: "r2" };
        case "openFile":
          return null;
        case "openFolderInVsCode":
          return options.openFolderInVsCode ? options.openFolderInVsCode() : null;
        case "vscode":
          return options.vscode ?? false;
        case "export":
          return options.exported ? options.exported() : true;
        case "revealFolder":
          return options.revealFolder ? options.revealFolder() : null;
        case "revealLogsFolder":
          return options.revealLogsFolder ? options.revealLogsFolder() : null;
        default:
          throw new Error(`Unexpected ${request.kind}`);
      }
    },
  });
}

function requests(calls: CommandCall[], kind: RuntimeRequest["kind"]): RuntimeRequest[] {
  return calls
    .map((call) => (call.payload as { request?: RuntimeRequest } | undefined)?.request)
    .filter((request): request is RuntimeRequest => request?.kind === kind);
}

function leaders(saved: LeaderConfig | null, status: LeaderStatus | null = null, dirty = false): Leaders {
  return {
    config: saved,
    saved,
    status,
    dirty,
    saving: false,
    changedOutside: false,
    error: null,
    recoveredFrom: null,
    edit: () => {},
    save: async () => true,
    discard: () => {},
    reload: () => {},
  };
}

function statusWith(portal: PortalStatus): LeaderStatus {
  return { error: null, suggestions: [], nativeInput: false, portal };
}

const SAVED: LeaderConfig = {
  leaders: [
    { id: "a", name: "Main", trigger: { key: "Control+Alt+Space", mode: "shortcut", holdMs: 300 }, helpMode: "delayed", helpDelayMs: 2000, items: [] },
    { id: "b", name: "Spare", trigger: { key: "", mode: "shortcut", holdMs: 300 }, helpMode: "delayed", helpDelayMs: 2000, items: [] },
  ],
};

interface Render {
  section?: SettingsSection;
  platform?: Platform;
  wayland?: boolean;
  value?: Leaders;
  updates?: Partial<Updates>;
  textSize?: Partial<TextSize>;
  workspaceSave?: SaveState;
}

function textSizeValue(overrides: Partial<TextSize> = {}): TextSize {
  return { scale: 110, set: vi.fn(async () => true), step: vi.fn(async () => true), ...overrides };
}

function updatesValue(overrides: Partial<Updates> = {}): Updates {
  return {
    version: "0.4.0",
    channel: "stable",
    available: null,
    state: "done",
    error: null,
    installing: null,
    installError: null,
    dialog: false,
    check: vi.fn(async () => {}),
    setChannel: vi.fn(async () => {}),
    install: vi.fn(async () => {}),
    openDialog: vi.fn(),
    closeDialog: vi.fn(),
    ...overrides,
  };
}

function Harness({ start, onClose, updates, textSize }: { start: SettingsSection; onClose: () => void; updates: Updates; textSize: TextSize }) {
  const [section, setSection] = useState(start);
  return <Settings section={section} onSection={setSection} onClose={onClose} updates={updates} textSize={textSize} />;
}

function settings({ section = "general", platform = "linux", wayland = false, value = leaders(SAVED), updates: overrides, textSize: sizeOverrides, workspaceSave = { state: "saved" } }: Render = {}) {
  const updates = updatesValue(overrides);
  const textSize = textSizeValue(sizeOverrides);
  const onClose = vi.fn();
  render(
    <HostContext.Provider value={{ platform, wayland }}>
      <LeadersContext.Provider value={value}>
        <WorkspacesContext.Provider value={{ snapshot: null, profiles: [], error: null, save: workspaceSave, change: () => {}, reload: async () => null }}>
          <ToastProvider>
            <Harness start={section} onClose={onClose} updates={updates} textSize={textSize} />
          </ToastProvider>
        </WorkspacesContext.Provider>
      </LeadersContext.Provider>
    </HostContext.Provider>,
  );
  return { onClose, updates, textSize };
}

function nav() {
  return screen.getByRole("navigation", { name: "Settings sections" });
}

describe("Settings", () => {
  it("opens on General, moves between sections and closes", async () => {
    backend();
    const { onClose } = settings();
    const dialog = screen.getByRole("dialog", { name: "Settings" });
    // The version is under About, not in the header.
    expect(dialog.querySelector(".eyebrow")).toBeNull();
    expect(within(nav()).getByRole("button", { name: "General" })).toHaveAttribute("aria-current", "true");
    expect(screen.getByRole("heading", { name: "General" })).toBeInTheDocument();
    fireEvent.click(within(nav()).getByRole("button", { name: "Updates" }));
    expect(screen.getByRole("heading", { name: "Updates" })).toBeInTheDocument();
    expect(within(nav()).getByRole("button", { name: "Updates" })).toHaveAttribute("aria-current", "true");
    fireEvent.click(screen.getByRole("button", { name: "Close" }));
    expect(onClose).toHaveBeenCalledOnce();
  });

  it("leaves the Workspace bar to its own page", () => {
    backend();
    settings({ platform: "macos" });
    expect(within(nav()).queryByRole("button", { name: "Workspace bar" })).not.toBeInTheDocument();
  });

  it("shows the version from the updates in About when the app's own is unknown", async () => {
    mockCommands({
      app_info: () => {
        throw new Error("no info");
      },
      runtime_request: ({ request }) => {
        if (request.kind === "permissions") throw new Error("no permissions");
        if (request.kind === "startAtLogin") throw new Error("unknown");
        if (request.kind === "background") throw new Error("unknown");
        throw new Error(`Unexpected ${request.kind}`);
      },
    });
    settings({ section: "about" });
    expect(await screen.findByText("0.4.0", { selector: ".about-ver" })).toBeInTheDocument();
  });

  describe("General", () => {
    it("turns Start at login on and off through the backend", async () => {
      const calls = backend({ startAtLogin: true });
      settings({ platform: "windows" });
      const toggle = screen.getByRole("switch", { name: "Start at login" });
      await waitFor(() => expect(toggle).toHaveAttribute("aria-checked", "true"));
      expect(screen.getByText("Nimble starts quietly in the notification area when you log in.")).toBeInTheDocument();
      fireEvent.click(toggle);
      await waitFor(() => expect(toggle).toHaveAttribute("aria-checked", "false"));
      expect(requests(calls, "setStartAtLogin")).toEqual([{ kind: "setStartAtLogin", enabled: false }]);
      expect(screen.queryByRole("switch", { name: "Resume window management at login" })).toBeNull();
      expect(requests(calls, "resumeWindowManagementAtLogin")).toEqual([]);
    });

    it("can change the resume preference only while Start at login is on", async () => {
      const calls = backend();
      settings({ platform: "macos" });
      const start = screen.getByRole("switch", { name: "Start at login" });
      const resume = screen.getByRole("switch", { name: "Resume window management at login" });
      expect(resume).toBeDisabled();
      expect(resume).toHaveAccessibleDescription("Turn on Start at login to use this setting.");
      fireEvent.click(resume);
      expect(requests(calls, "setResumeWindowManagementAtLogin")).toEqual([]);

      fireEvent.click(start);
      await waitFor(() => expect(resume).toBeEnabled());
      expect(resume).not.toHaveAccessibleDescription();
      expect(resume).toHaveAttribute("aria-checked", "false");

      fireEvent.click(resume);
      await waitFor(() => expect(resume).toHaveAttribute("aria-checked", "true"));
      fireEvent.click(start);
      await waitFor(() => expect(resume).toBeDisabled());
      expect(resume).toHaveAttribute("aria-checked", "true");
      expect(requests(calls, "setStartAtLogin")).toEqual([
        { kind: "setStartAtLogin", enabled: true },
        { kind: "setStartAtLogin", enabled: false },
      ]);
      expect(requests(calls, "setResumeWindowManagementAtLogin")).toEqual([
        { kind: "setResumeWindowManagementAtLogin", enabled: true },
      ]);
    });

    it("says why management stayed off at the last login", async () => {
      backend({ loginReason: "Another window manager was running at login: AeroSpace." });
      settings({ platform: "macos" });
      expect(await screen.findByText(/At the last login, management stayed off\. Another window manager was running at login: AeroSpace\./))
        .toBeInTheDocument();
    });

    it("loads this Mac's saved resume preference when Start at login is off", async () => {
      backend({ resumeAtLogin: true });
      settings({ platform: "macos" });
      await waitFor(() => expect(screen.getByRole("switch", { name: "Resume window management at login" }))
        .toHaveAttribute("aria-checked", "true"));
      expect(screen.getByRole("switch", { name: "Start at login" })).toHaveAttribute("aria-checked", "false");
    });

    it("says why Start at login could not change", async () => {
      backend({
        setStartAtLogin: () => {
          throw new Error("The login items list is locked");
        },
      });
      settings();
      fireEvent.click(screen.getByRole("switch", { name: "Start at login" }));
      expect(await screen.findByRole("alert")).toHaveTextContent("The login items list is locked");
      expect(screen.getByRole("switch", { name: "Start at login" })).toHaveAttribute("aria-checked", "false");
    });

    it("explains where Nimble keeps running, with or without a tray", async () => {
      backend({ tray: false });
      settings({ platform: "macos" });
      expect(await screen.findByText("Nimble keeps running so your leaders keep working. Open Nimble again to come back.")).toBeInTheDocument();
    });

    it("names the tray when there is one", async () => {
      backend({ tray: true });
      settings({ platform: "macos" });
      expect(await screen.findByText("Nimble keeps running in the menu bar so your leaders keep working.")).toBeInTheDocument();
    });

    it("leaves quitting to the tray or menu bar", () => {
      backend();
      settings();
      expect(screen.queryByRole("button", { name: "Quit Nimble" })).not.toBeInTheDocument();
    });
  });

  describe("Permissions", () => {
    it("on macOS shows what is needed, opens System Settings and rechecks", async () => {
      let permissions: Permissions = { accessibility: "needed", inputMonitoring: "allowed" };
      const calls = backend({ permissions: () => permissions });
      settings({ platform: "macos", section: "permissions" });
      expect(screen.getByText("What macOS needs to allow before Nimble can do its job.")).toBeInTheDocument();
      await waitFor(() => expect(within(nav()).getByRole("button", { name: "Permissions" }).querySelector(".pip")).toBeInTheDocument());
      const accessibility = screen.getByText("Accessibility").closest(".set-row") as HTMLElement;
      const input = screen.getByText("Input Monitoring").closest(".set-row") as HTMLElement;
      expect(within(accessibility).getByText("Needed")).toBeInTheDocument();
      expect(within(input).getByText("Allowed")).toBeInTheDocument();
      expect(within(input).queryByRole("button")).not.toBeInTheDocument();

      permissions = { accessibility: "allowed", inputMonitoring: "allowed" };
      fireEvent.click(within(accessibility).getByRole("button", { name: "Open System Settings" }));
      await waitFor(() => expect(within(accessibility).getByText("Allowed")).toBeInTheDocument());
      expect(requests(calls, "openPermission")).toEqual([{ kind: "openPermission", which: "accessibility" }]);
      expect(within(nav()).getByRole("button", { name: "Permissions" }).querySelector(".pip")).not.toBeInTheDocument();
    });

    it("rechecks when the window comes back into focus", async () => {
      let permissions: Permissions = { accessibility: "allowed", inputMonitoring: "needed" };
      backend({ permissions: () => permissions });
      settings({ platform: "macos", section: "permissions" });
      const input = screen.getByText("Input Monitoring").closest(".set-row") as HTMLElement;
      await waitFor(() => expect(within(screen.getByText("Accessibility").closest(".set-row") as HTMLElement).getByText("Allowed")).toBeInTheDocument());
      expect(within(input).getByText("Needed")).toBeInTheDocument();
      permissions = { accessibility: "allowed", inputMonitoring: "allowed" };
      fireEvent.focus(window);
      await waitFor(() => expect(within(input).getByText("Allowed")).toBeInTheDocument());
    });

    it("says why System Settings could not open", async () => {
      mockCommands({
        app_info: () => ({ name: "Nimble", version: "0.4.0" }),
        runtime_request: ({ request }) => {
          if (request.kind === "permissions") return { accessibility: "needed", inputMonitoring: "needed" };
          if (request.kind === "openPermission") throw new Error("System Settings is not available");
          throw new Error(`Unexpected ${request.kind}`);
        },
      });
      settings({ platform: "macos", section: "permissions" });
      const input = screen.getByText("Input Monitoring").closest(".set-row") as HTMLElement;
      fireEvent.click(within(input).getByRole("button", { name: "Open System Settings" }));
      expect(await screen.findByRole("alert")).toHaveTextContent("System Settings is not available");
    });

    it("on Windows has nothing to allow", () => {
      backend();
      settings({ platform: "windows", section: "permissions" });
      expect(screen.getByText("Nothing to allow")).toBeInTheDocument();
      expect(screen.getByText(/Windows doesn't ask for permissions/)).toBeInTheDocument();
      expect(screen.getByText("Ready")).toBeInTheDocument();
    });

    it("on Linux X11 has nothing to allow", () => {
      backend();
      settings({ platform: "linux", section: "permissions" });
      expect(screen.getByText("Nothing to allow")).toBeInTheDocument();
      expect(screen.getByText("X11 doesn't ask for permissions. Tap, Hold and shortcuts all work here.")).toBeInTheDocument();
    });

    it.each([
      [{ state: "bound" } as PortalStatus, "Wayland session. Your desktop registered Ctrl+Alt+Space for Nimble. Change them in your desktop's keyboard settings.", "Approved"],
      [{ state: "pending" } as PortalStatus, "Wayland session. Approve the shortcuts in your desktop's prompt.", null],
      [{ state: "unavailable", reason: "No portal service." } as PortalStatus, "Wayland session. Your desktop could not register the shortcuts. No portal service.", "Not available"],
      [{ state: "notUsed" } as PortalStatus, "Wayland session. Nimble asks your desktop to register each leader's shortcut.", null],
    ])("on Wayland explains the shortcuts portal when it is %o", (portal, text, pill) => {
      backend();
      settings({ platform: "linux", wayland: true, section: "permissions", value: leaders(SAVED, statusWith(portal)) });
      expect(screen.getByText("Shortcuts portal")).toBeInTheDocument();
      expect(screen.getByText(text)).toBeInTheDocument();
      if (pill) expect(screen.getByText(pill)).toBeInTheDocument();
      else expect(screen.queryByText(/Approved|Not available/)).not.toBeInTheDocument();
      expect(screen.getByText("nimble --leader")).toBeInTheDocument();
    });

    it("on Wayland says your leaders when none has a key", () => {
      backend();
      settings({ platform: "linux", wayland: true, section: "permissions", value: leaders({ leaders: [] }, statusWith({ state: "bound" })) });
      expect(screen.getByText(/registered your leaders for Nimble/)).toBeInTheDocument();
    });

    it("on Wayland copes before the status loads", () => {
      backend();
      settings({ platform: "linux", wayland: true, section: "permissions", value: leaders(null, null) });
      expect(screen.getByText("Wayland session. Nimble asks your desktop to register each leader's shortcut.")).toBeInTheDocument();
    });
  });

  describe("Configuration", () => {
    it("shows the folder and reveals it in the file manager", async () => {
      const calls = backend();
      settings({ platform: "macos", section: "configuration" });
      expect(await screen.findByText("/home/me/.config/nimble")).toBeInTheDocument();
      fireEvent.click(screen.getByRole("button", { name: "Show in Finder" }));
      await waitFor(() => expect(requests(calls, "revealFolder")).toHaveLength(1));
    });

    it("changes the folder and says so", async () => {
      const calls = backend({ chooseFolder: () => ({ ...SNAPSHOT, folder: "/home/me/Sync/nimble", revision: "r2" }) });
      settings({ section: "configuration" });
      await screen.findByText("/home/me/.config/nimble");
      fireEvent.click(screen.getByRole("button", { name: "Change…" }));
      expect(await screen.findByText("/home/me/Sync/nimble")).toBeInTheDocument();
      expect(screen.getByText("Configuration folder changed")).toBeInTheDocument();
      expect(requests(calls, "chooseFolder")).toHaveLength(1);
    });

    it("keeps the folder when choosing is cancelled", async () => {
      backend({ chooseFolder: () => null });
      settings({ section: "configuration" });
      await screen.findByText("/home/me/.config/nimble");
      fireEvent.click(screen.getByRole("button", { name: "Change…" }));
      await waitFor(() => expect(screen.getByText("/home/me/.config/nimble")).toBeInTheDocument());
      expect(screen.queryByText("Configuration folder changed")).not.toBeInTheDocument();
    });

    it("imports based on the loaded revision, then on the imported one", async () => {
      let revision = 1;
      const calls = backend({
        importConfig: () => {
          revision += 1;
          return { ...SNAPSHOT, revision: `r${revision}` };
        },
      });
      settings({ section: "configuration" });
      await screen.findByText("/home/me/.config/nimble");
      fireEvent.click(screen.getByRole("button", { name: "Import…" }));
      expect(await screen.findByText("Configuration imported")).toBeInTheDocument();
      fireEvent.click(screen.getByRole("button", { name: "Import…" }));
      await waitFor(() => expect(requests(calls, "import")).toHaveLength(2));
      expect(requests(calls, "import")).toEqual([{ kind: "import", basedOn: "r1" }, { kind: "import", basedOn: "r2" }]);
    });

    it.each<Platform>(["macos", "windows", "linux"])("does not expose computer naming on %s", async (platform) => {
      const calls = backend();
      settings({ section: "general", platform });
      await waitFor(() => expect(requests(calls, "background")).toHaveLength(1));
      expect(screen.queryByText("Computer name")).not.toBeInTheDocument();
      expect(screen.queryByRole("textbox", { name: "Computer name" })).not.toBeInTheDocument();
      expect(screen.queryByRole("button", { name: "Rename" })).not.toBeInTheDocument();
    });

    it("keeps the files and imports usable while a workspace save is refused, but not while one is pending", async () => {
      backend();
      settings({ section: "configuration", workspaceSave: { state: "failed", message: "workspaces.toml has a mistake." } });
      expect(await screen.findByRole("button", { name: "Open workspaces.toml in editor" })).toBeEnabled();
      await waitFor(() => expect(screen.getByRole("button", { name: "Import…" })).toBeEnabled());
      cleanup();
      backend();
      settings({ section: "configuration", workspaceSave: { state: "saving" } });
      expect(await screen.findByRole("button", { name: "Open workspaces.toml in editor" })).toBeDisabled();
    });

    it("renames a legacy Bench file only when asked", async () => {
      let renamed = false;
      const calls = backend({
        files: () => [{ ...FILES[1], name: renamed ? "benches.toml" : "workspaces.toml", canRename: !renamed }],
        renameBenchFile: () => {
          renamed = true;
          return { revision: "r2" };
        },
      });
      settings({ section: "configuration" });
      const rename = await screen.findByRole("button", { name: "Rename to benches.toml" });
      await waitFor(() => expect(rename).toBeEnabled());
      expect(requests(calls, "renameBenchFile")).toEqual([]);
      fireEvent.click(rename);
      expect(await screen.findByRole("button", { name: "Open benches.toml in editor" })).toBeEnabled();
      expect(requests(calls, "renameBenchFile")).toEqual([{ kind: "renameBenchFile", basedOn: "r1" }]);
    });

    it("imports on the revision after a change, such as one made in an editor", async () => {
      let revision = "r1";
      const calls = backend({ load: () => ({ ...SNAPSHOT, revision }), importConfig: () => ({ ...SNAPSHOT, revision: "r3" }) });
      settings({ section: "configuration" });
      await screen.findByText("/home/me/.config/nimble");
      revision = "r2";
      await act(() => emit(CONFIG_CHANGED_EVENT, { revision: "r2", file: "tiling" }));
      await waitFor(() => expect(requests(calls, "load")).toHaveLength(2));
      fireEvent.click(screen.getByRole("button", { name: "Import…" }));
      await waitFor(() => expect(requests(calls, "import")).toEqual([{ kind: "import", basedOn: "r2" }]));
    });

    it("imports a folder and opens a file in the editor", async () => {
      const calls = backend({ importConfig: () => ({ ...SNAPSHOT, revision: "r2" }) });
      settings({ section: "configuration" });
      fireEvent.click(await screen.findByRole("button", { name: "Open leaders.toml in editor" }));
      await waitFor(() => expect(requests(calls, "openFile")).toEqual([{ kind: "openFile", file: "leaders" }]));
      fireEvent.click(screen.getByRole("button", { name: "Import folder…" }));
      expect(await screen.findByText("Configuration imported")).toBeInTheDocument();
      expect(requests(calls, "importFolder")).toEqual([{ kind: "importFolder", basedOn: "r1" }]);
      expect(screen.getByText("settings.toml")).toBeInTheDocument();
    });

    it("opens files in VS Code, and the folder too, when VS Code is installed", async () => {
      const calls = backend({ vscode: true });
      settings({ section: "configuration" });
      fireEvent.click(await screen.findByRole("button", { name: "Open leaders.toml in VS Code" }));
      await waitFor(() => expect(requests(calls, "openFile")).toEqual([{ kind: "openFile", file: "leaders" }]));
      expect(screen.queryByRole("button", { name: "Open leaders.toml in editor" })).not.toBeInTheDocument();
      fireEvent.click(screen.getByRole("button", { name: "Open in VS Code" }));
      await waitFor(() => expect(requests(calls, "openFolderInVsCode")).toEqual([{ kind: "openFolderInVsCode" }]));
    });

    it("offers VS Code only when it is installed, and no in-app code editor", async () => {
      const calls = backend({ vscode: false });
      settings({ section: "configuration" });
      await screen.findByRole("button", { name: "Open leaders.toml in editor" });
      await waitFor(() => expect(requests(calls, "vscode")).toHaveLength(1));
      expect(screen.queryByRole("button", { name: "Open in VS Code" })).not.toBeInTheDocument();
      expect(screen.queryByRole("button", { name: /as code/ })).not.toBeInTheDocument();
    });

    it("says why opening the folder in VS Code failed", async () => {
      backend({ vscode: true, openFolderInVsCode: () => { throw new Error("VS Code could not be opened."); } });
      settings({ section: "configuration" });
      fireEvent.click(await screen.findByRole("button", { name: "Open in VS Code" }));
      expect(await screen.findByRole("alert")).toHaveTextContent("VS Code could not be opened.");
    });

    it("exports, saying so only when a file was written", async () => {
      let saved = false;
      const calls = backend({ exported: () => saved });
      settings({ section: "configuration" });
      await screen.findByText("/home/me/.config/nimble");
      fireEvent.click(screen.getByRole("button", { name: "Export…" }));
      await waitFor(() => expect(requests(calls, "export")).toHaveLength(1));
      expect(screen.queryByText("Configuration exported")).not.toBeInTheDocument();
      saved = true;
      fireEvent.click(screen.getByRole("button", { name: "Export…" }));
      expect(await screen.findByText("Configuration exported")).toBeInTheDocument();
    });

    it("says why a configuration request failed", async () => {
      backend({
        revealFolder: () => {
          throw new Error("No file manager");
        },
      });
      settings({ section: "configuration" });
      await screen.findByText("/home/me/.config/nimble");
      fireEvent.click(screen.getByRole("button", { name: "Show in Files" }));
      expect(await screen.findByRole("alert")).toHaveTextContent("No file manager");
    });

    it("says why the folder could not load", async () => {
      backend({
        load: () => {
          throw new Error("Folder is gone");
        },
      });
      settings({ section: "configuration" });
      expect(await screen.findByRole("alert")).toHaveTextContent("Folder is gone");
      expect(screen.getByText("…")).toBeInTheDocument();
      expect(screen.getByRole("button", { name: "Import…" })).toBeDisabled();
    });

    it("blocks importing and changing the folder while Leader Cuts has unsaved changes", async () => {
      backend();
      settings({ section: "configuration", value: leaders(SAVED, null, true) });
      await screen.findByText("/home/me/.config/nimble");
      expect(screen.getByRole("button", { name: "Change…" })).toBeDisabled();
      expect(screen.getByRole("button", { name: "Import…" })).toBeDisabled();
      expect(screen.getByRole("button", { name: "Export…" })).toBeEnabled();
      expect(screen.getByText("Save or discard your changes before editing or replacing the configuration files.")).toBeInTheDocument();
    });
  });

  describe("Updates", () => {
    it("says Nimble is up to date on Stable, and checks again when asked", async () => {
      backend();
      const { updates } = settings({ section: "updates" });
      expect(await screen.findByText("Nimble 0.4.0", { selector: "b" })).toBeInTheDocument();
      expect(screen.getByText("Stable · Up to date.")).toBeInTheDocument();
      expect(screen.getByText("Up to date")).toBeInTheDocument();
      expect(screen.getByRole("radio", { name: "Stable" })).toHaveAttribute("aria-checked", "true");
      expect(screen.getByText("Get updates after they've been tried on Edge.")).toBeInTheDocument();
      fireEvent.click(screen.getByRole("button", { name: "Check now" }));
      expect(updates.check).toHaveBeenCalledOnce();
    });

    it("names the version a check found and opens the Updates dialog", () => {
      backend();
      const available = { info: { current: "0.4.0", version: "0.5.0", date: null, changes: [] }, fake: false };
      const { updates } = settings({ section: "updates", updates: { available } });
      expect(screen.getByText("Nimble 0.5.0 is available")).toBeInTheDocument();
      expect(screen.queryByText("Up to date")).not.toBeInTheDocument();
      fireEvent.click(screen.getByRole("button", { name: "Install…" }));
      expect(updates.openDialog).toHaveBeenCalledOnce();
    });

    it("waits while a check runs", () => {
      backend();
      settings({ section: "updates", updates: { state: "checking" } });
      expect(screen.getByText("Stable · Checking for updates…")).toBeInTheDocument();
      expect(screen.getByRole("button", { name: "Checking…" })).toBeDisabled();
    });

    it("says why a check failed", () => {
      backend();
      settings({ section: "updates", updates: { state: "failed", error: "Could not check for updates: offline" } });
      expect(screen.getByText("Stable · Couldn't check for updates.")).toBeInTheDocument();
      expect(screen.getByRole("alert")).toHaveTextContent("Could not check for updates: offline");
    });

    it("switches to Edge, and only when the channel changes", () => {
      backend();
      const { updates } = settings({ section: "updates" });
      fireEvent.click(screen.getByRole("radio", { name: "Stable" }));
      expect(updates.setChannel).not.toHaveBeenCalled();
      fireEvent.click(screen.getByRole("radio", { name: "Edge" }));
      expect(updates.setChannel).toHaveBeenCalledWith("edge");
    });

    it("explains Edge and that moving back keeps this version", () => {
      backend();
      settings({ section: "updates", updates: { channel: "edge" } });
      expect(screen.getByText("Edge · Up to date.")).toBeInTheDocument();
      expect(screen.getByText("Get new features and fixes sooner. You may run into bugs.")).toBeInTheDocument();
      expect(screen.getByText(/moving back to Stable keeps this version/)).toBeInTheDocument();
    });

    it("says why the channel could not be saved", async () => {
      backend();
      settings({ section: "updates", updates: { setChannel: vi.fn(async () => Promise.reject("Could not save the update channel: read-only")) } });
      fireEvent.click(screen.getByRole("radio", { name: "Edge" }));
      expect(await screen.findByRole("alert")).toHaveTextContent("Could not save the update channel: read-only");
    });
  });
});

describe("Settings › Appearance", () => {
  function themed(options: { saved?: Theme; fail?: boolean } = {}) {
    const calls = mockCommands({
      app_info: () => ({ name: "Nimble", version: "0.4.0" }),
      runtime_request: ({ request }) => {
        if (request.kind === "permissions") return { accessibility: "notNeeded", inputMonitoring: "notNeeded" };
        throw new Error(`Unexpected ${request.kind}`);
      },
      theme: () => options.saved ?? "system",
      set_theme: ({ theme }) => {
        if (options.fail) throw new Error("Could not save the theme: disk full");
        return theme;
      },
    });
    return calls;
  }

  it("lives in its own section", async () => {
    themed();
    settings();
    fireEvent.click(within(nav()).getByRole("button", { name: "Appearance" }));
    expect(screen.getByRole("heading", { name: "Appearance" })).toBeInTheDocument();
    expect(await screen.findByRole("radiogroup", { name: "Theme" })).toBeInTheDocument();
    expect(screen.getByRole("slider", { name: "Text size" })).toBeInTheDocument();
  });

  it("switches between Auto, Light and Dark and shows the choice at once", async () => {
    const calls = themed({ saved: "dark" });
    settings({ section: "appearance" });
    const dark = await screen.findByRole("radio", { name: "Dark" });
    expect(dark).toHaveAttribute("aria-checked", "true");
    expect(screen.getByText("Always dark.")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("radio", { name: "Light" }));
    expect(document.documentElement.dataset.theme).toBe("light");
    await waitFor(() => expect(calls.some((call) => call.cmd === "set_theme" && (call.payload as { theme: Theme }).theme === "light")).toBe(true));
    fireEvent.click(screen.getByRole("radio", { name: "Auto" }));
    expect(document.documentElement.dataset.theme).toBeUndefined();
    expect(screen.getByText("Follows your computer's light or dark setting.")).toBeInTheDocument();
    // Choosing the current theme again saves nothing.
    const saves = calls.filter((call) => call.cmd === "set_theme").length;
    fireEvent.click(screen.getByRole("radio", { name: "Auto" }));
    expect(calls.filter((call) => call.cmd === "set_theme")).toHaveLength(saves);
  });

  it("goes back and says why when the theme cannot be saved", async () => {
    themed({ fail: true });
    settings({ section: "appearance" });
    fireEvent.click(await screen.findByRole("radio", { name: "Dark" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Could not save the theme: disk full");
    expect(screen.getByRole("radio", { name: "Auto" })).toHaveAttribute("aria-checked", "true");
    expect(document.documentElement.dataset.theme).toBeUndefined();
  });

    it("shows the text size and saves a new one only when the slider is let go", async () => {
      themed();
      const { textSize } = settings({ section: "appearance", platform: "macos" });
      const slider = screen.getByRole("slider", { name: "Text size" });
      expect(slider).toHaveValue("110");
      expect(slider).toHaveAttribute("min", "85");
      expect(slider).toHaveAttribute("max", "130");
      expect(slider).toHaveAttribute("step", "5");
      expect(screen.getByText(/⌘ \+, ⌘ - and ⌘ 0 change it too/)).toBeInTheDocument();
      fireEvent.change(slider, { target: { value: "125" } });
      expect(slider).toHaveAttribute("aria-valuetext", "125%");
      expect(textSize.set).not.toHaveBeenCalled();
      fireEvent.pointerUp(slider);
      expect(textSize.set).toHaveBeenCalledWith(125);
    });

    it("goes back to the saved size when a new one cannot be saved", async () => {
      themed();
      const { textSize } = settings({ section: "appearance", textSize: { set: vi.fn(async () => false) } });
      const slider = screen.getByRole("slider", { name: "Text size" });
      fireEvent.change(slider, { target: { value: "90" } });
      fireEvent.keyUp(slider);
      expect(textSize.set).toHaveBeenCalledWith(90);
      await waitFor(() => expect(slider).toHaveValue("110"));
      // Letting go without a change saves nothing.
      fireEvent.blur(slider);
      expect(textSize.set).toHaveBeenCalledOnce();
      expect(screen.getByText(/Ctrl \+, Ctrl - and Ctrl 0/)).toBeInTheDocument();
    });

});

describe("Settings › About", () => {
  it("sits last and shows the version, channel and system", async () => {
    backend();
    settings({ platform: "linux", wayland: true });
    const sections = within(nav()).getAllByRole("button").map((button) => button.textContent);
    expect(sections[sections.length - 1]).toBe("About");
    fireEvent.click(within(nav()).getByRole("button", { name: "About" }));
    expect(screen.getByRole("img", { name: "Nimble" })).toBeInTheDocument();
    expect(await screen.findByText("0.4.0", { selector: ".about-ver" })).toBeInTheDocument();
    expect(screen.getByText("Linux · Wayland")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Updates…" }));
    expect(screen.getByRole("heading", { name: "Updates" })).toBeInTheDocument();
  });

  it("names macOS, Windows and X11", () => {
    backend();
    settings({ section: "about", platform: "macos" });
    expect(screen.getByText("macOS")).toBeInTheDocument();
    cleanup();
    settings({ section: "about", platform: "windows" });
    expect(screen.getByText("Windows")).toBeInTheDocument();
  });

  it("opens the logs folder and reports when the file manager cannot open it", async () => {
    const revealLogsFolder = vi.fn<() => null>().mockReturnValueOnce(null).mockImplementationOnce(() => {
      throw new Error("File manager unavailable");
    });
    const calls = backend({ revealLogsFolder });
    settings({ section: "about" });
    const button = screen.getByRole("button", { name: "Open logs folder" });
    fireEvent.click(button);
    await waitFor(() => expect(requests(calls, "revealLogsFolder")).toHaveLength(1));
    fireEvent.click(button);
    expect(await screen.findByText(/Could not open logs: .*File manager unavailable/)).toBeInTheDocument();
    expect(requests(calls, "revealLogsFolder")).toHaveLength(2);
  });

  it("copies a link instead of opening it", async () => {
    backend();
    const writeText = vi.fn(async () => {});
    Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
    settings({ section: "about", platform: "linux" });
    expect(screen.getByText("Linux · X11")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Copy the source code link" }));
    expect(writeText).toHaveBeenCalledWith("https://github.com/kerwincarpede/nimble");
    expect(await screen.findByText("Link copied")).toBeInTheDocument();
    writeText.mockRejectedValueOnce(new Error("denied"));
    fireEvent.click(screen.getByRole("button", { name: "Copy the documentation link" }));
    expect(await screen.findByText("Couldn't copy the link")).toBeInTheDocument();
  });
});

describe("Settings › Leader menu", () => {
  it("is a section of its own", async () => {
    mockCommands({
      app_info: () => ({ name: "Nimble", version: "0.4.0" }),
      runtime_request: ({ request }) => {
        if (request.kind === "permissions") return { accessibility: "notNeeded", inputMonitoring: "notNeeded" };
        throw new Error(`Unexpected ${request.kind}`);
      },
      leader_request: ({ request }) => {
        if (request.kind === "menuSettings") return { style: "glassList", place: "bottom", screen: "main", seeThrough: 30, roundness: 16, motion: "calm" };
        throw new Error(`Unexpected ${request.kind}`);
      },
    });
    settings({ section: "leaderMenu" });
    expect(within(nav()).getByRole("button", { name: "Leader menu" })).toHaveAttribute("aria-current", "true");
    expect(screen.getByRole("heading", { name: "Leader menu" })).toBeInTheDocument();
    expect(await screen.findByRole("radio", { name: "Bottom" })).toHaveAttribute("aria-checked", "true");
  });
});
