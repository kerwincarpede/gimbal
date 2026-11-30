import { useEffect, useState } from "react";
import { runtime } from "../runtime/api";
import type { BackgroundStatus, PermissionName, Permissions } from "../runtime/types";
import { useLeaders } from "../leader/useLeaders";
import { appInfo } from "./api";
import { Switch } from "./controls";
import Dialog from "./Dialog";
import { Icon, type IconName } from "./icons";
import { keyLabel } from "./keys";
import { fileManager, trayName, useHost } from "./platform";
import { useToast } from "./toast";
import type { SettingsSection } from "./openSettings";
import "./settings.css";


const SECTIONS: { id: SettingsSection; label: string; icon: IconName }[] = [
  { id: "general", label: "General", icon: "gear" },
  { id: "permissions", label: "Permissions", icon: "lock" },
  { id: "configuration", label: "Configuration", icon: "config" },
  { id: "updates", label: "Updates", icon: "update" },
];

interface Props {
  section: SettingsSection;
  onSection: (section: SettingsSection) => void;
  onClose: () => void;
  /** The version the startup check offered, or null when up to date or unknown. */
  update: string | null;
}

/** Settings, in a dialog: General, Permissions, Configuration and Updates. */
export default function Settings({ section, onSection, onClose, update }: Props) {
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
          {section === "general" && <General />}
          {section === "permissions" && <PermissionsSection permissions={permissions} onChange={setPermissions} />}
          {section === "configuration" && <Configuration />}
          {section === "updates" && <Updates version={version} update={update} />}
        </div>
      </div>
    </Dialog>
  );
}

function General() {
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
            <p>Importing never trusts commands. You review and trust each one yourself.</p>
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

function Updates({ version, update }: { version: string | null; update: string | null }) {
  return (
    <>
      <div>
        <h3>Updates</h3>
        <p className="sub">Gimbal asks before it installs anything.</p>
      </div>
      <section className="set-group">
        <div className="set-row">
          <div>
            <b>Gimbal {version ?? ""}</b>
            <p>Stable · checked when Gimbal started.</p>
          </div>
          {update ? (
            <span className="pill warn"><Icon name="update" />Gimbal {update} is ready</span>
          ) : (
            <span className="pill ok"><Icon name="check" />Up to date</span>
          )}
        </div>
      </section>
      <p className="privacy">
        <Icon name="shield" />
        <span>Gimbal goes online to check for updates when it starts. No account, no analytics.</span>
      </p>
    </>
  );
}
