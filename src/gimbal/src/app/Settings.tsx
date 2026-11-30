import { useEffect, useState, type CSSProperties } from "react";
import { runtime } from "../runtime/api";
import type { BackgroundStatus, PermissionName, Permissions } from "../runtime/types";
import MenuSettingsSection from "../leader/MenuSettingsSection";
import { useLeaders } from "../leader/useLeaders";
import { appInfo } from "./api";
import { Segmented, Switch } from "./controls";
import Dialog from "./Dialog";
import { Icon, type IconName } from "./icons";
import { keyLabel, settingsShortcut } from "./keys";
import { fileManager, trayName, useHost } from "./platform";
import { useToast } from "./toast";
import type { SettingsSection } from "./openSettings";
import { TEXT_SCALE } from "./textSize";
import type { TextSize } from "./useTextSize";
import type { UpdateChannel } from "./updates";
import { channelName, type Updates } from "./useUpdates";
import "./settings.css";

const SECTIONS: { id: SettingsSection; label: string; icon: IconName }[] = [
  { id: "general", label: "General", icon: "gear" },
  { id: "leaderMenu", label: "Leader menu", icon: "menu" },
  { id: "permissions", label: "Permissions", icon: "lock" },
  { id: "configuration", label: "Configuration", icon: "config" },
  { id: "updates", label: "Updates", icon: "update" },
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

/** Settings, in a dialog: General, Leader menu, Permissions, Configuration and Updates. */
export default function Settings({ section, onSection, onClose, updates, textSize }: Props) {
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
    <Dialog title="Settings" eyebrow={version ? `Gimbal ${version}` : "Gimbal"} onClose={onClose} className="set" top>
      <div className="set-grid">
        <nav className="set-nav" aria-label="Settings sections">
          {SECTIONS.map(({ id, label, icon }) => (
            <button key={id} type="button" className="sn" aria-current={id === section} onClick={() => onSection(id)}>
              <Icon name={icon} />
              {label}
              {id === "permissions" && needs && <span className="pip" title="Needs attention" />}
            </button>
          ))}
        </nav>
        <div className="set-body enter" key={section}>
          {section === "general" && <General textSize={textSize} />}
          {section === "leaderMenu" && <MenuSettingsSection />}
          {section === "permissions" && <PermissionsSection permissions={permissions} onChange={setPermissions} />}
          {section === "configuration" && <Configuration />}
          {section === "updates" && <UpdatesSection updates={updates} />}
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
        <p>How large Gimbal and the leader menu are drawn. {mod} +, {mod} - and {mod} 0 change it too.</p>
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

function General({ textSize }: { textSize: TextSize }) {
  const { platform } = useHost();
  const [startAtLogin, setStartAtLogin] = useState(false);
  const [background, setBackground] = useState<BackgroundStatus | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  useEffect(() => {
    runtime({ kind: "startAtLogin" }).then(setStartAtLogin).catch(() => setStartAtLogin(false));
    runtime({ kind: "background" }).then(setBackground).catch(() => setBackground(null));
  }, []);
  const tray = trayName(platform);
  return (
    <>
      <div>
        <h3>General</h3>
        <p className="sub">Your workspaces and Leader Cuts have their own pages. Everything else is here.</p>
      </div>
      <section className="set-group">
        <TextSizeRow textSize={textSize} />
      </section>
      <section className="set-group">
        <div className="set-row">
          <div>
            <b>Start at login</b>
            <p>Gimbal starts quietly in the {tray} when you log in.</p>
          </div>
          <Switch
            label="Start at login"
            checked={startAtLogin}
            onChange={(enabled) => runtime({ kind: "setStartAtLogin", enabled }).then(setStartAtLogin).catch((e: unknown) => setMessage(String(e)))}
          />
        </div>
        <div className="set-row">
          <div>
            <b>Closing the window</b>
            <p>
              {background?.tray === false
                ? "Gimbal keeps running so your leaders keep working. Open Gimbal again to come back."
                : `Gimbal keeps running in the ${tray} so your leaders keep working.`}
            </p>
          </div>
        </div>
      </section>
      <section className="set-group">
        <div className="set-row">
          <div>
            <b>Quit Gimbal</b>
            <p>Your leaders stop working until you open Gimbal again.</p>
          </div>
          <button type="button" className="btn sm danger" onClick={() => void runtime({ kind: "quit" }).catch((e: unknown) => setMessage(String(e)))}>
            <Icon name="power" />
            Quit Gimbal
          </button>
        </div>
      </section>
      {message && <p className="msg bad" role="alert">{message}</p>}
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
          <button type="button" className="btn sm signal" onClick={() => onOpen(name)}>Open System Settings</button>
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
        <PermissionRow name="accessibility" title="Accessibility" text="Lets Gimbal move and resize windows." state={permissions?.accessibility ?? "needed"} onOpen={open} />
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
                ? `Wayland session. Your desktop registered ${keys.join(" and ") || "your leaders"} for Gimbal. Change them in your desktop's keyboard settings.`
                : portal?.state === "pending"
                  ? "Wayland session. Approve the shortcuts in your desktop's prompt."
                  : portal?.state === "unavailable"
                    ? `Wayland session. Your desktop could not register the shortcuts. ${portal.reason}`
                    : "Wayland session. Gimbal asks your desktop to register each leader's shortcut."}
            </p>
          </div>
          {portal?.state === "bound" ? <span className="pill ok"><Icon name="check" />Approved</span> : portal?.state === "unavailable" ? <span className="pill warn"><Icon name="warn" />Not available</span> : null}
        </div>
        <div className="set-row">
          <div>
            <b>No portal on your desktop?</b>
            <p>Add a desktop shortcut that runs <span className="mono">gimbal --leader</span> to open your first leader's menu.</p>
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
              ? "Windows doesn't ask for permissions. Windows running as administrator can't be moved, and Gimbal tells you when that happens."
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
        <p className="sub">What {name} needs to allow before Gimbal can do its job.</p>
      </div>
      <section className="set-group">{rows}</section>
      {message && <p className="msg bad" role="alert">{message}</p>}
    </>
  );
}

function Configuration() {
  const { platform } = useHost();
  const { dirty } = useLeaders();
  const toast = useToast();
  const [folder, setFolder] = useState<string | null>(null);
  const [revision, setRevision] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const load = () => runtime({ kind: "load" }).then((snapshot) => {
    setFolder(snapshot.folder);
    setRevision(snapshot.revision);
  });
  useEffect(() => {
    load().catch((e: unknown) => setMessage(String(e)));
  }, []);
  const fail = (e: unknown) => setMessage(String(e));
  const replaced = (next: { folder: string; revision: string } | null, text: string) => {
    if (!next) return;
    setFolder(next.folder);
    setRevision(next.revision);
    setMessage(null);
    toast(text);
  };
  return (
    <>
      <div>
        <h3>Configuration</h3>
        <p className="sub">Workspaces and Leader Cuts are saved in one folder.</p>
      </div>
      <section className="set-group">
        <div className="set-row">
          <div className="set-wide">
            <b>Folder</b>
            <p>Point it at a synced folder to use the same setup on another computer.</p>
            <code className="path">{folder ?? "…"}</code>
          </div>
          <div className="row">
            <button type="button" className="btn sm" disabled={dirty} onClick={() => runtime({ kind: "chooseFolder" }).then((next) => replaced(next, "Configuration folder changed")).catch(fail)}>
              Change…
            </button>
            <button type="button" className="btn sm" onClick={() => runtime({ kind: "revealFolder" }).catch(fail)}>
              Show in {fileManager(platform)}
            </button>
          </div>
        </div>
        <div className="set-row">
          <div>
            <b>Import and export</b>
            <p>Importing replaces your whole configuration, including its commands.</p>
          </div>
          <div className="row">
            <button type="button" className="btn sm" disabled={dirty || !revision} onClick={() => revision && runtime({ kind: "import", basedOn: revision }).then((next) => replaced(next, "Configuration imported")).catch(fail)}>
              Import…
            </button>
            <button type="button" className="btn sm" onClick={() => runtime({ kind: "export" }).then((saved) => saved && toast("Configuration exported")).catch(fail)}>
              Export…
            </button>
          </div>
        </div>
      </section>
      {dirty && <p className="msg warn">Save or discard your Leader Cuts changes before importing or changing the folder.</p>}
      {message && <p className="msg bad" role="alert">{message}</p>}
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
          ? `Gimbal ${available.info.version} is available.`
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
        <p className="sub">Gimbal checks when it starts and every few hours, and shows Update available in the toolbar. Nothing installs until you choose to.</p>
      </div>
      <section className="set-group">
        <div className="set-row">
          <div>
            <b>Gimbal {version ?? ""}</b>
            <p>{name ? `${name} · ` : ""}{status}</p>
          </div>
          <div className="row">
            {available ? (
              <>
                <span className="pill warn"><Icon name="update" />Gimbal {available.info.version} is available</span>
                <button type="button" className="btn sm signal" onClick={updates.openDialog}>Install…</button>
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
      {channel === "edge" && <p className="msg warn">Gimbal never installs an older version, so moving back to Stable keeps this version until Stable passes it.</p>}
      {state === "failed" && updates.error && <p className="msg bad" role="alert">{updates.error}</p>}
      {message && <p className="msg bad" role="alert">{message}</p>}
      <p className="privacy">
        <Icon name="shield" />
        <span>Gimbal goes online only to check GitHub for updates. No account, no analytics.</span>
      </p>
    </>
  );
}
