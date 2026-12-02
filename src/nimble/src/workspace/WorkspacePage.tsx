import { useCallback, useEffect, useMemo, useState } from "react";
import Dialog from "../app/Dialog";
import { Icon } from "../app/icons";
import { useHost } from "../app/platform";
import { useToast } from "../app/toast";
import type { LeaderFocus } from "../leader/LeaderPage";
import { workspacePaths } from "../leader/triggers";
import { useLeaders } from "../leader/useLeaders";
import { workspace, type AppRule, type Displays, type OpenWindows, type Profile } from "./api";
import Arrange from "./Arrange";
import { healthOf, needsAttention, useHealthChecks } from "./health";
import Inspector from "./Inspector";
import { sameAppIdentity } from "./layouts";
import NewWorkspace, { type Start } from "./NewWorkspace";
import Plate from "./Plate";
import { duplicateProfile, metaLine, plural } from "./profile";
import { settledCount } from "./run";
import { useActivation } from "./useActivation";
import { useWorkspaces, workspacesSettled } from "./useWorkspaces";
import CodeEditor from "../runtime/CodeEditor";
import { runtime } from "../runtime/api";
import FileText from "../app/FileText";
import "./workspace.css";

interface Props {
  onShowLeader: (focus: LeaderFocus) => void;
  /** Opens the New workspace dialog at once, as first-run setup asks. */
  initialStart?: Start | null;
}

/** Workspaces: the list on the left and the selected workspace's inspector. */
export default function WorkspacePage({ onShowLeader, initialStart = null }: Props) {
  const { platform, wayland } = useHost();
  const { snapshot, profiles, error, save, change, reload } = useWorkspaces();
  const [asCode, setAsCode] = useState<string | null>(null);
  const [codeError, setCodeError] = useState<string | null>(null);
  const { config } = useLeaders();
  const toast = useToast();
  const activation = useActivation();
  const [selected, setSelected] = useState<string | null>(null);
  const [arrived, setArrived] = useState<string | null>(null);
  const [creating, setCreating] = useState<Start | null>(initialStart);
  const [adjusting, setAdjusting] = useState(false);
  const [deskNames, setDeskNames] = useState<string[] | null>(null);
  const [excludeRules, setExcludeRules] = useState<AppRule[]>([]);
  const [displays, setDisplays] = useState<Displays | null>(null);
  const [open, setOpen] = useState<OpenWindows | null>(null);
  const [dismissed, setDismissed] = useState<Set<string>>(new Set());
  const [hiddenRun, setHiddenRun] = useState<number | null>(null);
  const allItems = useMemo(() => profiles.flatMap((profile) => profile.items), [profiles]);
  const checks = useHealthChecks(allItems, platform);
  const health = useCallback((item: Profile["items"][number]) => healthOf(item, platform, checks.installed), [platform, checks]);

  useEffect(() => {
    const read = () => workspace({ kind: "displays" }).then(setDisplays).catch(() => {});
    void read();
    window.addEventListener("focus", read);
    return () => window.removeEventListener("focus", read);
  }, []);

  useEffect(() => {
    let current = true;
    workspace({ kind: "deskNames" })
      .then((names) => { if (current) setDeskNames(names ?? null); })
      .catch(() => { if (current) setDeskNames(null); });
    workspace({ kind: "appRules" })
      .then((rules) => { if (current) setExcludeRules(rules?.exclude ?? []); })
      .catch(() => { if (current) setExcludeRules([]); });
    return () => { current = false; };
  }, [snapshot?.revision]);

  // Open windows feed only the suggestion after a launch, so they are read
  // only while there is one, not on every focus.
  const lastRun = activation.activation?.id ?? null;
  useEffect(() => {
    if (lastRun === null) return;
    const read = () => workspace({ kind: "openWindows" }).then(setOpen).catch(() => setOpen(null));
    void read();
    window.addEventListener("focus", read);
    return () => window.removeEventListener("focus", read);
  }, [lastRun]);

  const current = profiles.find(({ id }) => id === selected) ?? profiles[0] ?? null;
  const run = activation.activation && activation.activation.id !== hiddenRun ? activation.activation : null;
  const running = activation.active;
  const attention = profiles.filter((profile) => profile.items.some((item) => needsAttention(health(item))));

  const profileChange = (next: Profile, options?: { quiet?: boolean }) => change((list) => list.map((profile) => (profile.id === next.id ? next : profile)), options);

  const suggestionFor = (profile: Profile) => {
    if (!open?.available || !activation.activation || activation.activation.profileName !== profile.name) return null;
    const missing = open.windows.find((window) => !dismissed.has(`${profile.id}:${window.appName}`)
      && !profile.items.some((item) => {
        const target = item.targets[platform];
        return target.type === "app" && sameAppIdentity(target.app, window.app);
      }));
    if (!missing) return null;
    return {
      name: missing.appName,
      add: () => {
        profileChange({ ...profile, items: [...profile.items, { id: crypto.randomUUID(), label: missing.appName, targets: { windows: { type: "unavailable" }, macos: { type: "unavailable" }, linux: { type: "unavailable" }, [platform]: { type: "app", app: missing.app } } }] });
        toast(`Added ${missing.appName} to ${profile.name}`);
      },
      dismiss: () => setDismissed((before) => new Set(before).add(`${profile.id}:${missing.appName}`)),
    };
  };

  if (!snapshot || error) {
    return (
      <div className="loading" role="status">
        {error ? (
          <>
            <p><FileText text={error} /></p>
            <button type="button" className="btn" onClick={() => void reload()}>Try again</button>
          </>
        ) : "Loading benches…"}
      </div>
    );
  }

  const dialog = creating && (
    <NewWorkspace
      profiles={profiles}
      displays={displays} deskNames={deskNames} excludeRules={excludeRules}
      start={creating}
      onClose={() => setCreating(null)}
      onCreate={(profile) => {
        change((list) => [...list, profile]);
        setCreating(null);
        setSelected(profile.id);
        setArrived(profile.id);
        toast(`Created ${profile.name}`);
      }}
    />
  );

  const openCode = async () => {
    setCodeError(null);
    try {
      const files = await runtime({ kind: "files" });
      const benches = files.filter(({ name }) => name === "benches.toml" || name === "workspaces.toml");
      if (benches.length !== 1) {
        setCodeError("Move one of benches.toml or workspaces.toml out of the configuration folder.");
        return;
      }
      setAsCode(benches[0].name.replace(/\.toml$/, ""));
    } catch (reason) {
      setCodeError(String(reason));
    }
  };
  const editAsCode = (
    <button type="button" className="btn sm" disabled={!workspacesSettled(save)} title={!workspacesSettled(save) ? "Wait for your changes to save first" : undefined} onClick={() => void openCode()}>Edit as code</button>
  );
  const codeDialog = asCode && <CodeEditor file={asCode} onClose={() => setAsCode(null)} />;
  const codeNotice = codeError && <p className="msg bad" role="alert"><FileText text={codeError} /></p>;

  if (!profiles.length) {
    return (
      <>
        <div className="emptyws">
          <svg className="empty-art" viewBox="0 0 220 90" aria-hidden="true">
            <rect x="2" y="4" width="132" height="76" rx="6" fill="none" style={{ stroke: "var(--ink-3)" }} strokeWidth="1.5" />
            <rect x="146" y="30" width="72" height="50" rx="5" fill="none" style={{ stroke: "var(--ink-3)" }} strokeWidth="1.5" />
            <rect x="10" y="12" width="74" height="60" rx="3" fill="none" style={{ stroke: "var(--line-2)" }} strokeDasharray="4 3" strokeWidth="1.5" />
            <rect x="90" y="12" width="36" height="60" rx="3" fill="none" style={{ stroke: "var(--line-2)" }} strokeDasharray="4 3" strokeWidth="1.5" />
            <rect x="153" y="37" width="58" height="36" rx="3" fill="none" style={{ stroke: "var(--line-2)" }} strokeDasharray="4 3" strokeWidth="1.5" />
            <circle cx="47" cy="42" r="4" style={{ fill: "var(--signal)" }} />
          </svg>
          <h2>Open a whole project in one go</h2>
          <p>A bench opens the apps, folders, websites and commands a project needs, then puts each window where it belongs.</p>
          <div className="row">
            <button type="button" className="btn signal" onClick={() => setCreating("capture")}><Icon name="capture" />From what's open now</button>
            <button type="button" className="btn" onClick={() => setCreating("blank")}><Icon name="blank" />Start blank</button>
            {editAsCode}
          </div>
          {codeNotice}
        </div>
        {dialog}
        {codeDialog}
      </>
    );
  }

  return (
    <div className="split">
      <aside className="list-pane" aria-label="Benches">
        <div className="lp-head">
          <h1>Benches</h1>
          <div className="row">
            {editAsCode}
            <button type="button" className="btn signal sm" onClick={() => setCreating("start")}><Icon name="plus" />New</button>
          </div>
        </div>
        {codeDialog}
        {codeNotice}
        <p className="lp-sub">{plural(profiles.length, "bench", "benches")}</p>
        {attention.length > 0 && (
          <button type="button" className="health-sum" onClick={() => setSelected(attention[0].id)}>
            <Icon name="warn" />
            {plural(attention.length, "bench", "benches")} {attention.length === 1 ? "needs" : "need"} attention
          </button>
        )}
        {snapshot.recoveredFrom && <p className="notice warn file-notice" role="status"><Icon name="warn" /><span>Opened the last good copy of your configuration. <FileText text={snapshot.recoveredFrom} /></span></p>}
        <ul className="wsl" aria-label="Bench list">
          {profiles.map((profile) => {
            const keys = workspacePaths(config?.leaders ?? [], profile.id).find((path) => path.mode === "activate");
            const issues = profile.items.filter((item) => needsAttention(health(item))).length;
            const mine = run && run.profileName === profile.name && (run.state === "running" || run.state === "cancelling") ? run : null;
            const damaged = snapshot.profileErrors[profile.id];
            return (
              <li key={profile.id}>
                <button type="button" className={`wsr${profile.id === current?.id ? " sel" : ""}${profile.id === arrived ? " flash" : ""}`} aria-current={profile.id === current?.id} aria-label={`${profile.name}, ${damaged ? "needs fixing" : metaLine(profile, platform, wayland)}${keys ? `, keys ${keys.keys.join(" ")}` : ""}${issues > 0 || damaged ? ", needs attention" : ""}`} onClick={() => setSelected(profile.id)}>
                  <Plate profile={profile} />
                  <span className="wsr-txt">
                    <b>{profile.name}</b>
                    <small>{damaged ? "Needs fixing" : metaLine(profile, platform, wayland)}</small>
                  </span>
                  <span className="wsr-end">
                    {keys?.keys.map((key, index) => <kbd key={index} className="kc xs">{key}</kbd>)}
                    {(issues > 0 || damaged) && <span className="hdot" title={damaged ?? `${plural(issues, "item")} ${issues === 1 ? "needs" : "need"} attention`} />}
                  </span>
                  {mine && <span className="rowprog" aria-hidden="true"><i style={{ width: `${(settledCount(mine) / Math.max(1, mine.items.length)) * 100}%` }} /></span>}
                </button>
                <button type="button" className="wsr-go" aria-label={`Launch ${profile.name}`} disabled={running || !profile.items.length || !!damaged} onClick={() => void activation.activate(profile.id, snapshot)}>
                  <Icon name="play" />
                </button>
              </li>
            );
          })}
        </ul>
        <div className="lp-foot">
          <p className="engrave">Tip</p>
          <p className="faint">Hover a bench and press <Icon name="play" /> to launch it without opening it.</p>
        </div>
      </aside>
      <section className="insp-pane" aria-label="Selected bench">
        {current && (
          <>
            {snapshot.profileErrors[current.id] && <p className="notice bad" role="alert"><Icon name="warn" />{snapshot.profileErrors[current.id]}</p>}
            <Inspector
              key={current.id}
              profile={current}
              profiles={profiles}
              displays={displays} deskNames={deskNames} excludeRules={excludeRules}
              save={save}
              health={health}
              activation={run}
              running={running}
              busy={activation.busy}
              arrive={arrived === current.id}
              suggestion={suggestionFor(current)}
              activityVersion={run && !running ? run.id : 0}
              onChange={profileChange}
              onLaunch={() => void activation.activate(current.id, snapshot)}
              onSwitch={() => void activation.switchBench(current.id, snapshot)}
              onRearrange={() => void activation.restore(current.id, snapshot)}
              onCancel={() => run && void activation.cancel(run.id)}
              onDoneRun={() => run && setHiddenRun(run.id)}
              onDuplicate={() => {
                const copy = duplicateProfile(current, profiles);
                change((list) => [...list, copy]);
                setSelected(copy.id);
                setArrived(copy.id);
                toast(`Duplicated as ${copy.name}`);
              }}
              onDelete={() => {
                change((list) => list.filter(({ id }) => id !== current.id));
                setSelected(null);
                toast(`Deleted ${current.name}`, "info");
              }}
              onAdjust={() => setAdjusting(true)}
              onShowLeader={onShowLeader}
            />
            {activation.error && <p className="msg bad" role="alert">{activation.error}</p>}
          </>
        )}
      </section>
      {dialog}
      {adjusting && current && (
        <Dialog title={current.name} eyebrow="Arrange windows" onClose={() => setAdjusting(false)} footer={
          <>
            <span className="why"><Icon name="info" />Changes save as you go.</span>
            <button type="button" className="btn signal" onClick={() => setAdjusting(false)}>Done</button>
          </>
        }>
          <div className="dlg-body">
            <Arrange profile={current} displays={displays} deskNames={deskNames} excludeRules={excludeRules} onChange={profileChange} />
          </div>
        </Dialog>
      )}
    </div>
  );
}
