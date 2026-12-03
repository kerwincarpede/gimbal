import { useCallback, useEffect, useId, useState, type CSSProperties } from "react";
import FileText from "./FileText";
import BarSettingsSection from "../bar/BarSettingsSection";
import { listen } from "@tauri-apps/api/event";
import { CONFIG_CHANGED_EVENT, runtime } from "../runtime/api";
import type { BackgroundStatus, ConfigFile, PermissionName, Permissions } from "../runtime/types";
import MenuSettingsSection from "../leader/MenuSettingsSection";
import { useLeaders } from "../leader/useLeaders";
import { useWorkspaces, workspacesSettled } from "../workspace/useWorkspaces";
import { appInfo } from "./api";
import { Segmented, Switch } from "./controls";
import Dialog from "./Dialog";
import NimbleLogo from "./NimbleLogo";
import { Icon, type IconName } from "./icons";
import { keyLabel, settingsShortcut } from "./keys";
import { fileManager, trayName, useHost } from "./platform";
import { openConfigFile, useVsCode } from "../runtime/editor";
import { liveWorkspaces } from "../live-workspaces/api";
import { useToast } from "./toast";
import type { SettingsSection } from "./openSettings";
import { TEXT_SCALE } from "./textSize";
import { setTheme, showTheme, theme as savedTheme, type Theme } from "./theme";
import type { TextSize } from "./useTextSize";
import type { UpdateChannel } from "./updates";
import { channelName, type Updates } from "./useUpdates";
import "./settings.css";

const SECTIONS: { id: SettingsSection; label: string; icon: IconName }[] = [
  { id: "general", label: "General", icon: "gear" },
  { id: "appearance", label: "Appearance", icon: "palette" },
  { id: "leaderMenu", label: "Leader menu", icon: "menu" },
  { id: "workspaceBar", label: "Workspace bar", icon: "tiles" },
  { id: "permissions", label: "Permissions", icon: "lock" },
  { id: "configuration", label: "Configuration", icon: "config" },
  { id: "updates", label: "Updates", icon: "update" },
  { id: "about", label: "About", icon: "info" },
];

/** Where Nimble lives online. Shown to copy, never opened from here. */
const LINKS = [
  { label: "Documentation", text: "Guides for Benches, Workspaces, Leader Cuts and the Hyper key.", url: "https://kerwincarpede.github.io/nimble/" },
  { label: "Source code", text: "Nimble's code, issues and discussions on GitHub.", url: "https://github.com/kerwincarpede/nimble" },
  { label: "Releases", text: "What changed in each version, Stable and Edge.", url: "https://github.com/kerwincarpede/nimble/releases" },
];

interface Props {
  section: SettingsSection;
  onSection: (section: SettingsSection) => void;
  onClose: () => void;
  /** This copy's version and channel, and what checking for updates found. */
  updates: Updates;
  /** The text size on this computer. */
  textSize: TextSize;
}

/** Nimble’s settings, with host-specific sections where needed. */
export default function Settings({ section, onSection, onClose, updates, textSize }: Props) {
  const { platform } = useHost();
  const [version, setVersion] = useState<string | null>(null);
  const [permissions, setPermissions] = useState<Permissions | null>(null);

  useEffect(() => {
    appInfo().then((info) => setVersion(info.version)).catch(() => {});
    const check = () => runtime({ kind: "permissions" }).then(setPermissions).catch(() => {});
    void check();
    window.addEventListener("focus", check);
    return () => window.removeEventListener("focus", check);
  }, []);

  const needs = permissions && (permissions.accessibility === "needed" || permissions.inputMonitoring === "needed");

  return (
    <Dialog title="Settings" onClose={onClose} className="set" top>
      <div className="set-grid">
        <nav className="set-nav" aria-label="Settings sections">
          {SECTIONS.filter(({ id }) => id !== "workspaceBar" || platform === "macos").map(({ id, label, icon }) => (
            <button key={id} type="button" className="sn" aria-current={id === section} onClick={() => onSection(id)}>
              <Icon name={icon} />
              {label}
              {id === "permissions" && needs && <span className="pip" title="Needs attention" />}
            </button>
          ))}
        </nav>
        <div className="set-body enter" key={section}>
          {section === "general" && <General />}
          {section === "appearance" && <Appearance textSize={textSize} />}
          {section === "leaderMenu" && <MenuSettingsSection />}
          {section === "workspaceBar" && platform === "macos" && <BarSettingsSection />}
          {section === "permissions" && <PermissionsSection permissions={permissions} onChange={setPermissions} />}
          {section === "configuration" && <Configuration />}
          {section === "updates" && <UpdatesSection updates={updates} />}
          {section === "about" && <About version={version} updates={updates} onUpdates={() => onSection("updates")} />}
        </div>
      </div>
    </Dialog>
  );
}

/**
 * The text size slider. It shows the value while dragging but saves only on
 * release, so the window does not rescale under the pointer mid-drag.
 */
function TextSizeRow({ textSize }: { textSize: TextSize }) {
  const { platform } = useHost();
  const value = textSize.scale;
  // What is being dragged, tied to the saved value it started from: once a
  // new value is saved (or comes from the keys) the slider shows that.
  const [dragging, setDragging] = useState<{ from: number; to: number } | null>(null);
  const draft = dragging && dragging.from === value ? dragging.to : value;
  const commit = () => {
    if (draft === value) return;
    const attempt = { from: value, to: draft };
    void textSize.set(draft).then((saved) => {
      // Shows the saved value again, unless another drag has started since.
      if (saved) return;
      setDragging((current) => (current?.from === attempt.from && current.to === attempt.to ? null : current));
    });
  };
  const fill = ((draft - TEXT_SCALE.min) * 100) / (TEXT_SCALE.max - TEXT_SCALE.min);
  const mod = settingsShortcut(platform).split(" ")[0];
  return (
    <div className="set-row">
      <div>
        <b><label htmlFor="text-size">Text size</label></b>
        <p>How large Nimble and the leader menu are drawn. {mod} +, {mod} - and {mod} 0 change it too.</p>
      </div>
      <span className="scale-slider">
        <span className="scale-a small" aria-hidden="true">A</span>
        <input
          id="text-size"
          type="range"
          min={TEXT_SCALE.min}
          max={TEXT_SCALE.max}
          step={TEXT_SCALE.step}
          value={draft}
          aria-valuetext={`${draft}%`}
          style={{ "--p": `${fill}%` } as CSSProperties}
          onChange={(event) => setDragging({ from: value, to: Number(event.target.value) })}
          onPointerUp={commit}
          onKeyUp={commit}
          onBlur={commit}
        />
        <span className="scale-a large" aria-hidden="true">A</span>
        <output className="mono" htmlFor="text-size">{draft}%</output>
      </span>
    </div>
  );
}

const THEMES: { value: Theme; label: string; icon: IconName; text: string }[] = [
  { value: "system", label: "Auto", icon: "auto", text: "Follows your computer's light or dark setting." },
  { value: "light", label: "Light", icon: "sun", text: "Always light." },
  { value: "dark", label: "Dark", icon: "moon", text: "Always dark." },
];

/** Light, Dark or Auto, saved on this computer and shown in every window at once. */
function ThemeRow() {
  const [theme, setChoice] = useState<Theme | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  useEffect(() => {
    savedTheme().then(setChoice).catch(() => setChoice("system"));
  }, []);
  const choose = (next: Theme) => {
    if (next === theme) return;
    const before = theme;
    setChoice(next);
    setMessage(null);
    // Shown here at once; the backend tells the other windows.
    showTheme(next);
    setTheme(next).catch((e: unknown) => {
      setChoice(before);
      if (before) showTheme(before);
      setMessage(String(e));
    });
  };
  const current = THEMES.find((option) => option.value === (theme ?? "system")) ?? THEMES[0];
  return (
    <>
      <div className="set-row">
        <div>
          <b>Theme</b>
          <p>{current.text}</p>
        </div>
        {theme && (
          <Segmented<Theme>
            label="Theme"
            size="sm"
            value={theme}
            onChange={choose}
            options={THEMES.map((option) => ({ value: option.value, label: <span className="theme-opt"><Icon name={option.icon} />{option.label}</span> }))}
          />
        )}
      </div>
      {message && <p className="msg bad" role="alert"><FileText text={message} /></p>}
    </>
  );
}

function Appearance({ textSize }: { textSize: TextSize }) {
  return (
    <>
      <div>
        <h3>Appearance</h3>
        <p className="sub">How Nimble looks on this computer. The leader menu's own look is under Leader menu.</p>
      </div>
      <section className="set-group">
        <ThemeRow />
      </section>
      <section className="set-group">
        <TextSizeRow textSize={textSize} />
      </section>
    </>
  );
}

function General() {
  const { platform } = useHost();
  const resumeReasonId = useId();
  const [startAtLogin, setStartAtLogin] = useState(false);
  const [resumeAtLogin, setResumeAtLogin] = useState<boolean | null>(null);
  const [loginReason, setLoginReason] = useState<string | null>(null);
  const [background, setBackground] = useState<BackgroundStatus | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  useEffect(() => {
    runtime({ kind: "startAtLogin" }).then(setStartAtLogin).catch(() => setStartAtLogin(false));
    runtime({ kind: "background" }).then(setBackground).catch(() => setBackground(null));
  }, []);
  useEffect(() => {
    if (platform === "macos") {
      runtime({ kind: "resumeWindowManagementAtLogin" })
        .then(setResumeAtLogin)
        .catch((e: unknown) => setMessage(String(e)));
      liveWorkspaces({ kind: "status" })
        .then((status) => setLoginReason(status.loginManagementReason ?? null))
        .catch(() => {});
    }
  }, [platform]);
  const tray = trayName(platform);
  return (
    <>
      <div>
        <h3>General</h3>
        <p className="sub">How Nimble runs on this computer. Its theme and text size are under Appearance.</p>
      </div>
      <section className="set-group">
        <div className="set-row">
          <div>
            <b>Start at login</b>
            <p>Nimble starts quietly in the {tray} when you log in.</p>
          </div>
          <Switch
            label="Start at login"
            checked={startAtLogin}
            onChange={(enabled) => runtime({ kind: "setStartAtLogin", enabled }).then(setStartAtLogin).catch((e: unknown) => setMessage(String(e)))}
          />
        </div>
        {platform === "macos" && (
          <div className="set-row">
            <div>
              <b>Resume window management at login</b>
              <p>Saved on this Mac only. At login, Nimble brings back parked windows before resuming management. It needs Accessibility access, and any other window manager must be off.</p>
              {!startAtLogin && <p id={resumeReasonId}>Turn on Start at login to use this setting.</p>}
              {loginReason && <p className="msg warn" role="status">At the last login, management stayed off. {loginReason} Turn it on from Workspaces when you’re ready.</p>}
            </div>
            <Switch
              label="Resume window management at login"
              checked={resumeAtLogin ?? false}
              disabled={!startAtLogin || resumeAtLogin === null}
              describedBy={!startAtLogin ? resumeReasonId : undefined}
              onChange={(enabled) => runtime({ kind: "setResumeWindowManagementAtLogin", enabled })
                .then(setResumeAtLogin)
                .catch((e: unknown) => setMessage(String(e)))}
            />
          </div>
        )}
        <div className="set-row">
          <div>
            <b>Closing the window</b>
            <p>
              {background?.tray === false
                ? "Nimble keeps running so your leaders keep working. Open Nimble again to come back."
                : `Nimble keeps running in the ${tray} so your leaders keep working.`}
            </p>
          </div>
        </div>
      </section>
      {message && <p className="msg bad" role="alert"><FileText text={message} /></p>}
    </>
  );
}

function PermissionRow({ name, title, text, state, onOpen }: { name: PermissionName; title: string; text: string; state: string; onOpen: (name: PermissionName) => void }) {
  return (
    <div className="set-row">
      <div>
        <b>{title}</b>
        <p>{text}</p>
      </div>
      {state === "allowed" ? (
        <span className="pill ok"><Icon name="check" />Allowed</span>
      ) : (
        <span className="row">
          <span className="pill warn"><Icon name="warn" />Needed</span>
          <button type="button" className="btn sm ink" onClick={() => onOpen(name)}>Open System Settings</button>
        </span>
      )}
    </div>
  );
}

function PermissionsSection({ permissions, onChange }: { permissions: Permissions | null; onChange: (next: Permissions) => void }) {
  const { platform, wayland } = useHost();
  const { saved, status } = useLeaders();
  const [message, setMessage] = useState<string | null>(null);
  const open = (which: PermissionName) => {
    runtime({ kind: "openPermission", which })
      .then(() => runtime({ kind: "permissions" }).then(onChange))
      .catch((e: unknown) => setMessage(String(e)));
  };
  const keys = (saved?.leaders ?? []).filter((l) => l.trigger.key).map((l) => keyLabel(l.trigger.key, platform));
  const name = { macos: "macOS", windows: "Windows", linux: "Linux" }[platform];
  let rows;
  if (platform === "macos") {
    rows = (
      <>
        <PermissionRow name="accessibility" title="Accessibility" text="Lets Nimble move, resize and park windows for Workspaces and Benches." state={permissions?.accessibility ?? "needed"} onOpen={open} />
        <PermissionRow name="inputMonitoring" title="Input Monitoring" text="Needed for Tap and Hold leaders, such as Right ⌘ and Hold Tab." state={permissions?.inputMonitoring ?? "needed"} onOpen={open} />
      </>
    );
  } else if (platform === "linux" && wayland) {
    const portal = status?.portal;
    rows = (
      <>
        <div className="set-row">
          <div>
            <b>Shortcuts portal</b>
            <p>
              {portal?.state === "bound"
                ? `Wayland session. Your desktop registered ${keys.join(" and ") || "your leaders"} for Nimble. Change them in your desktop's keyboard settings.`
                : portal?.state === "pending"
                  ? "Wayland session. Approve the shortcuts in your desktop's prompt."
                  : portal?.state === "unavailable"
                    ? `Wayland session. Your desktop could not register the shortcuts. ${portal.reason}`
                    : "Wayland session. Nimble asks your desktop to register each leader's shortcut."}
            </p>
          </div>
          {portal?.state === "bound" ? <span className="pill ok"><Icon name="check" />Approved</span> : portal?.state === "unavailable" ? <span className="pill warn"><Icon name="warn" />Not available</span> : null}
        </div>
        <div className="set-row">
          <div>
            <b>No portal on your desktop?</b>
            <p>Add a desktop shortcut that runs <span className="mono">nimble --leader</span> to open your first leader's menu.</p>
          </div>
        </div>
      </>
    );
  } else {
    rows = (
      <div className="set-row">
        <div>
          <b>Nothing to allow</b>
          <p>
            {platform === "windows"
              ? "Windows doesn't ask for permissions. Windows running as administrator can't be moved, and Nimble tells you when that happens."
              : "X11 doesn't ask for permissions. Tap, Hold and shortcuts all work here."}
          </p>
        </div>
        <span className="pill ok"><Icon name="check" />Ready</span>
      </div>
    );
  }
  return (
    <>
      <div>
        <h3>Permissions</h3>
        <p className="sub">What {name} needs to allow before Nimble can do its job.</p>
      </div>
      <section className="set-group">{rows}</section>
      {message && <p className="msg bad" role="alert"><FileText text={message} /></p>}
    </>
  );
}

const FILE_HELP: Record<string, string> = {
  "tiling.toml": "Workspaces, displays, keys, layout and app rules.",
  "benches.toml": "Benches, their apps and their window targets.",
  "workspaces.toml": "Benches. This is the older filename.",
};

function Configuration() {
  const { platform } = useHost();
  const { dirty: leadersDirty } = useLeaders();
  const { save: workspaceSave } = useWorkspaces();
  // Drafts must settle before a file is replaced.
  const dirty = leadersDirty || !workspacesSettled(workspaceSave);
  const toast = useToast();
  const [folder, setFolder] = useState<string | null>(null);
  const [revision, setRevision] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const [files, setFiles] = useState<ConfigFile[]>([]);
  const vscode = useVsCode();
  const [renaming, setRenaming] = useState(false);
  const locked = dirty || renaming;
  const listFiles = useCallback(() => runtime({ kind: "files" }).then(setFiles), []);
  const load = useCallback(() => Promise.all([
    listFiles(),
    runtime({ kind: "load" }).then((snapshot) => {
      setFolder(snapshot.folder);
      setRevision(snapshot.revision);
      setMessage(snapshot.benchError ?? snapshot.recoveredFrom);
    }),
  ]), [listFiles]);
  useEffect(() => {
    load().catch((e: unknown) => setMessage(String(e)));
    // Any change, from Nimble or outside it, moves the revision imports use.
    const stop = listen(CONFIG_CHANGED_EVENT, () => void load().catch((e: unknown) => setMessage(String(e))));
    return () => void stop.then((unlisten) => unlisten()).catch(() => {});
  }, [load]);
  const fail = (e: unknown) => setMessage(String(e));
  const renameBenchFile = (basedOn: string) => {
    setRenaming(true);
    runtime({ kind: "renameBenchFile", basedOn }).then(({ revision }) => {
      setRevision(revision);
      setMessage(null);
      toast("Renamed to benches.toml");
      return listFiles();
    }).catch(fail).finally(() => setRenaming(false));
  };
  const replaced = (next: { folder: string; revision: string } | null, text: string) => {
    if (!next) return;
    setFolder(next.folder);
    setRevision(next.revision);
    setMessage(null);
    toast(text);
    listFiles().catch(fail);
  };
  return (
    <>
      <div>
        <h3>Configuration</h3>
        <p className="sub">Every setting is saved in commented TOML files in one folder, ready to keep with your dotfiles.</p>
      </div>
      <section className="set-group">
        <div className="set-row">
          <div className="set-wide">
            <b>Folder</b>
            <p>Point it at a synced folder, or link ~/.config/nimble to your dotfiles, to use the same setup on another computer.</p>
            <code className="path">{folder ?? "…"}</code>
          </div>
          <div className="row">
            <button type="button" className="btn sm" disabled={locked} onClick={() => runtime({ kind: "chooseFolder" }).then((next) => replaced(next, "Configuration folder changed")).catch(fail)}>
              Change…
            </button>
            <button type="button" className="btn sm" onClick={() => runtime({ kind: "revealFolder" }).catch(fail)}>
              Show in {fileManager(platform)}
            </button>
            {vscode && (
              <button type="button" className="btn sm" onClick={() => runtime({ kind: "openFolderInVsCode" }).catch(fail)}>
                Open in VS Code
              </button>
            )}
          </div>
        </div>
        <div className="set-row">
          <div className="set-wide">
            <b>Files</b>
            <p>Open them in VS Code or your text editor. Nimble keeps your comments and reloads a file when it changes. Linked files stay linked when Nimble saves.</p>
            <ul className="cfg-files">
              {files.map((file) => (
                <li key={file.name}>
                  <div>
                    <code className="path">{file.name}</code>
                    {file.linked && <span className="faint small"> · Linked</span>}
                    {FILE_HELP[file.name] && <div className="faint small">{FILE_HELP[file.name]}</div>}
                    {file.canRename && <div className="faint small">Rename it back in your file manager to undo.</div>}
                  </div>
                  <span className="row">
                    {file.canRename && (
                      <button type="button" className="btn sm" disabled={locked || !revision} onClick={() => revision && renameBenchFile(revision)}>
                        Rename to benches.toml
                      </button>
                    )}
                    <button type="button" className="btn sm" aria-label={`Open ${file.name} in ${vscode ? "VS Code" : "editor"}`} disabled={locked} onClick={() => openConfigFile(file.name.replace(/\.toml$/, "")).then(load).catch(fail)}>
                      {vscode ? "Open in VS Code" : "Open in editor"}
                    </button>
                  </span>
                </li>
              ))}
            </ul>
          </div>
        </div>
        <div className="set-row">
          <div>
            <b>Import and export</b>
            <p>Export saves your configuration in one zip. Keep only one Bench file in the folder before exporting. Importing a zip or folder replaces your configuration, including its commands, and runs nothing.</p>
          </div>
          <div className="row">
            <button type="button" className="btn sm" disabled={locked || !revision} onClick={() => revision && runtime({ kind: "import", basedOn: revision }).then((next) => replaced(next, "Configuration imported")).catch(fail)}>
              Import…
            </button>
            <button type="button" className="btn sm" disabled={locked || !revision} onClick={() => revision && runtime({ kind: "importFolder", basedOn: revision }).then((next) => replaced(next, "Configuration imported")).catch(fail)}>
              Import folder…
            </button>
            <button type="button" className="btn sm" disabled={renaming} onClick={() => runtime({ kind: "export" }).then((saved) => saved && toast("Configuration exported")).catch(fail)}>
              Export…
            </button>
          </div>
        </div>
      </section>
      {dirty && <p className="msg warn">Save or discard your changes before editing or replacing the configuration files.</p>}
      {message && <p className="msg bad" role="alert"><FileText text={message} /></p>}
    </>
  );
}

const CHANNELS: { value: UpdateChannel; text: string }[] = [
  { value: "stable", text: "Get updates after they've been tried on Edge." },
  { value: "edge", text: "Get new features and fixes sooner. You may run into bugs." },
];

function UpdatesSection({ updates }: { updates: Updates }) {
  const { version, channel, available, state, installing } = updates;
  const [message, setMessage] = useState<string | null>(null);
  const name = channel ? channelName(channel) : "";
  const status = installing
    ? "Installing…"
    : state === "checking"
      ? "Checking for updates…"
      : state === "failed"
        ? "Couldn't check for updates."
        : available
          ? `Nimble ${available.info.version} is available.`
          : "Up to date.";
  const switchTo = (next: UpdateChannel) => {
    if (next === channel) return;
    setMessage(null);
    updates.setChannel(next).catch((e: unknown) => setMessage(String(e)));
  };
  return (
    <>
      <div>
        <h3>Updates</h3>
        <p className="sub">Nimble checks when it starts and every few hours, and shows Update available in the toolbar. Nothing installs until you choose to.</p>
      </div>
      <section className="set-group">
        <div className="set-row">
          <div>
            <b>Nimble {version ?? ""}</b>
            <p>{name ? `${name} · ` : ""}{status}</p>
          </div>
          <div className="row">
            {available ? (
              <>
                <span className="pill warn"><Icon name="update" />Nimble {available.info.version} is available</span>
                <button type="button" className="btn sm ink" onClick={updates.openDialog}>Install…</button>
              </>
            ) : (
              <>
                {state === "done" && <span className="pill ok"><Icon name="check" />Up to date</span>}
                <button type="button" className="btn sm" disabled={state === "checking"} onClick={() => void updates.check()}>
                  {state === "checking" ? "Checking…" : "Check now"}
                </button>
              </>
            )}
          </div>
        </div>
        <div className="set-row">
          <div>
            <b>Update channel</b>
            <p>{CHANNELS.find((option) => option.value === (channel ?? "stable"))?.text}</p>
          </div>
          {channel && (
            <Segmented<UpdateChannel>
              label="Update channel"
              size="sm"
              value={channel}
              onChange={switchTo}
              options={CHANNELS.map((option) => ({ value: option.value, label: channelName(option.value) }))}
            />
          )}
        </div>
      </section>
      {channel === "edge" && <p className="msg warn">Nimble never installs an older version, so moving back to Stable keeps this version until Stable passes it.</p>}
      {state === "failed" && updates.error && <p className="msg bad" role="alert">{updates.error}</p>}
      {message && <p className="msg bad" role="alert"><FileText text={message} /></p>}
      <p className="privacy">
        <Icon name="shield" />
        <span>Nimble goes online only to check GitHub for updates. No account, no analytics.</span>
      </p>
    </>
  );
}

/** Which system this copy runs on, as people call it. */
function systemName(platform: string, wayland: boolean): string {
  if (platform === "macos") return "macOS";
  if (platform === "windows") return "Windows";
  return wayland ? "Linux · Wayland" : "Linux · X11";
}

/** About: the logo, this copy's version and system, where Nimble lives online, and what it never sends. */
function About({ version, updates, onUpdates }: { version: string | null; updates: Updates; onUpdates: () => void }) {
  const { platform, wayland } = useHost();
  const toast = useToast();
  const shown = version ?? updates.version;
  const copy = (url: string) => {
    void navigator.clipboard?.writeText(url).then(() => toast("Link copied"), () => toast("Couldn't copy the link"));
  };
  return (
    <>
      <div className="about-hero">
        <NimbleLogo size={44} />
        <p>Benches and leader keys for Windows, macOS and Linux. Put every window where it belongs, and reach anything in a key or two.</p>
      </div>
      <section className="set-group">
        <div className="set-row">
          <div>
            <b>Version</b>
            <p>{updates.available ? `Nimble ${updates.available.info.version} is available.` : "Nimble checks for updates when it starts and every few hours."}</p>
          </div>
          <span className="row">
            <span className="mono about-ver">{shown ?? "…"}</span>
            {updates.channel && <span className={`chan ${updates.channel}`}>{channelName(updates.channel)}</span>}
            <button type="button" className="btn sm" onClick={onUpdates}>Updates…</button>
          </span>
        </div>
        <div className="set-row">
          <div>
            <b>Running on</b>
            <p>Nimble works the same on Windows, macOS and Linux, on X11 and Wayland.</p>
          </div>
          <span className="pill">{systemName(platform, wayland)}</span>
        </div>
        <div className="set-row">
          <div>
            <b>Command logs</b>
            <p>Recent window manager command results are kept on this computer.</p>
          </div>
          <button type="button" className="btn sm" onClick={() => runtime({ kind: "revealLogsFolder" }).catch((error: unknown) => toast(`Could not open logs: ${String(error)}`, "warn"))}>
            Open logs folder
          </button>
        </div>
      </section>
      <section className="set-group" aria-label="Links">
        {LINKS.map((link) => (
          <div key={link.url} className="set-row">
            <div>
              <b>{link.label}</b>
              <p>{link.text}</p>
              <code className="path about-url">{link.url}</code>
            </div>
            <button type="button" className="btn sm" aria-label={`Copy the ${link.label.toLowerCase()} link`} onClick={() => copy(link.url)}>
              <Icon name="copy" />
              Copy link
            </button>
          </div>
        ))}
      </section>
      <p className="privacy">
        <Icon name="shield" />
        <span>Nimble goes online only to check GitHub for updates. No account, no analytics, and your setup stays on this computer.</span>
      </p>
    </>
  );
}
