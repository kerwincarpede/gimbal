import { useEffect, useState } from "react";
import { Segmented } from "../app/controls";
import { Icon } from "../app/icons";
import { keyLabel } from "../app/keys";
import { useHost } from "../app/platform";
import { useToast } from "../app/toast";
import { itemsAt } from "../leader/navigation";
import { replaceAt } from "../leader/tree";
import { menusOf, suggestKey, workspacePaths } from "../leader/triggers";
import { useAutosave } from "../leader/useAutosave";
import { useLeaders } from "../leader/useLeaders";
import { useWorkspaces } from "./useWorkspaces";
import type { LeaderFocus } from "../leader/LeaderPage";
import { RESERVED_ITEM_KEYS } from "../leader/keymap";
import { keyText } from "../leader/menuKeys";
import { activityText, when } from "./activity";
import { workspace, type ActivityEntry, type Displays, type Profile } from "./api";
import { Canvas } from "./Arrange";
import { layoutTopologyLabel, placeFromWindows, sameTopology } from "./layouts";
import { canRearrange, plural, targetSummary } from "./profile";

/** The last few launches and rearranges, kept on this computer only. */
export function Activity({ profileId, version }: { profileId: string; version: number }) {
  const [entries, setEntries] = useState<ActivityEntry[] | null>(null);
  useEffect(() => {
    let current = true;
    workspace({ kind: "activity", profileId })
      .then((next) => current && setEntries(next))
      .catch(() => current && setEntries([]));
    return () => {
      current = false;
    };
  }, [profileId, version]);
  return (
    <section className="wi-sec" aria-label="Activity">
      <p className="engrave">Activity</p>
      {entries?.length ? (
        <ul className="acts">
          {entries.slice(0, 4).map((entry) => {
            const { text, tone } = activityText(entry);
            return (
              <li key={entry.at}>
                <span className={`d ${tone}`} />
                <b>{when(entry.at)}</b>
                <span>{text}</span>
              </li>
            );
          })}
        </ul>
      ) : (
        <p className="faint small">Not launched yet. Launches, switches and rearranges show up here.</p>
      )}
    </section>
  );
}

interface WindowsProps {
  profile: Profile;
  displays: Displays | null;
  onAdjust: () => void;
}

/** Thumbnails of each display setup, with Update from what's open and Adjust. */
export function WindowsSection({ profile, displays, onAdjust }: WindowsProps) {
  const { platform, wayland } = useHost();
  const { change } = useWorkspaces();
  const toast = useToast();
  const [busy, setBusy] = useState(false);
  const mine = (profile.layouts ?? []).filter((layout) => layout.platform === platform);
  const connected = displays?.displays.map((display) => display.id) ?? [];
  const [chosen, setChosen] = useState<number | null>(null);
  const index = Math.min(chosen ?? Math.max(0, mine.findIndex((layout) => sameTopology(layout.displays, connected))), Math.max(0, mine.length - 1));
  const setup = mine[index];

  if (platform === "linux" && wayland) {
    return (
      <section className="wi-sec" aria-label="Windows">
        <div className="wi-sec-head">
          <div>
            <p className="engrave">Windows</p>
            <p className="sub">Wayland can't move other apps' windows. Nimble runs your compositor command instead, and can't check where windows end up.</p>
          </div>
        </div>
        {profile.waylandCommand ? (
          <code className="path">{targetSummary({ type: "command", command: profile.waylandCommand })}</code>
        ) : (
          <p className="faint small">No compositor command yet.</p>
        )}
        <div className="win-acts">
          <button type="button" className="btn sm" onClick={onAdjust}><Icon name="edit" />{profile.waylandCommand ? "Change command…" : "Add a command…"}</button>
        </div>
      </section>
    );
  }

  const update = () => {
    setBusy(true);
    workspace({ kind: "openWindows" })
      .then((open) => {
        if (!open.available) {
          toast(open.reason ?? "Nimble can't see the open windows here.", "warn");
          return;
        }
        const { placed } = placeFromWindows(profile, platform, open.displays, open.windows);
        if (!placed) {
          toast(`None of ${profile.name}'s apps has a window open.`, "warn");
          return;
        }
        // Apply to the workspace as it is now: edits made while windows were read stay.
        change((list) => list.map((p) => (p.id === profile.id ? { ...p, layouts: placeFromWindows(p, platform, open.displays, open.windows).layouts } : p)));
        setChosen(null);
        toast(`Saved where ${plural(placed, "window")} ${placed === 1 ? "is" : "are"} now`);
      })
      .catch((reason: unknown) => toast(String(reason), "warn"))
      .finally(() => setBusy(false));
  };

  if (!setup) {
    return (
      <section className="wi-sec" aria-label="Windows">
        <div className="wi-sec-head">
          <div>
            <p className="engrave">Windows</p>
            <p className="sub">No layout yet, so windows open wherever their apps put them.</p>
          </div>
        </div>
        <div className="win-acts">
          <button type="button" className="btn sm" disabled={busy || !profile.items.length} onClick={update}><Icon name="capture" />Capture from what's open</button>
          <button type="button" className="btn sm ghost" onClick={onAdjust}>Arrange by hand…</button>
        </div>
      </section>
    );
  }
  const name = layoutTopologyLabel(setup, displays?.displays ?? []);
  return (
    <section className="wi-sec" aria-label="Windows">
      <div className="wi-sec-head">
        <div>
          <p className="engrave">Windows<span className="count">{mine.length}</span></p>
          <p className="sub">Nimble uses the setup that matches the displays you have connected.</p>
        </div>
        <div className="setups" role="tablist" aria-label="Display setups">
          {mine.map((layout, i) => (
            <button key={i} type="button" role="tab" className="tab" aria-selected={i === index} onClick={() => setChosen(i)}>
              {layoutTopologyLabel(layout, displays?.displays ?? [])}
              <small>{sameTopology(layout.displays, connected) ? "connected now" : plural(layout.displays.length, "display")}</small>
            </button>
          ))}
        </div>
      </div>
      <Canvas profile={profile} layout={setup} live={displays} platform={platform} mini />
      <div className="win-acts">
        <button type="button" className="btn sm" disabled={busy} onClick={update}>
          {busy ? <span className="spin" /> : <Icon name="update" />}
          Update from what's open
        </button>
        <button type="button" className="btn sm ghost" onClick={onAdjust}>Adjust…</button>
        <span className="faint">{plural(setup.placements.length, "window")} placed on {name}</span>
      </div>
    </section>
  );
}

const ROWS = ["1234567890", "qwertyuiop", "asdfghjkl", "zxcvbnm"];

interface CutsProps {
  profile: Profile;
  onShowLeader: (focus: LeaderFocus) => void;
}

/** The keys that reach this workspace, and Add to Leader Cuts. */
export function LeaderCutsSection({ profile, onShowLeader }: CutsProps) {
  const { platform, wayland } = useHost();
  const { config, edit } = useLeaders();
  const [autosave] = useAutosave();
  const toast = useToast();
  const [giving, setGiving] = useState(false);
  const [leaderId, setLeaderId] = useState<string | null>(null);
  const [menu, setMenu] = useState("[]");
  const [mode, setMode] = useState<"activate" | "switch" | "restore">("activate");
  const leaders = config?.leaders ?? [];
  const paths = workspacePaths(leaders, profile.id);
  const leader = leaders.find(({ id }) => id === leaderId) ?? leaders[0];
  const path = JSON.parse(menu) as string[];
  const level = leader ? itemsAt(leader.items, path) ?? [] : [];
  const taken = new Set(level.map((item) => item.key));
  const suggestion = suggestKey(profile.name, [...taken, ...RESERVED_ITEM_KEYS]);
  const rearrange = canRearrange(profile, platform, wayland);

  const give = (key: string) => {
    if (!config || !leader) return;
    const prefix = mode === "restore" ? "Rearrange" : mode === "switch" ? "Switch" : "Launch";
    const verb = mode === "restore" ? "rearranges" : mode === "switch" ? "switches to" : "launches";
    const item = { type: "workspace" as const, key, autoLabel: true, label: `${prefix} ${profile.name}`, profileId: profile.id, mode };
    edit({ leaders: leaders.map((l) => (l.id === leader.id ? { ...l, items: replaceAt(l.items, path, [...level, item]) } : l)) });
    setGiving(false);
    toast(`${keyLabel(leader.trigger.key, platform)} then ${[...path, key].map((k) => keyText(k, platform)).join(" ")} ${verb} ${profile.name}.${autosave ? "" : " Save Leader Cuts to keep it."}`, "info");
  };

  return (
    <section className="wi-sec" aria-label="Leader Cuts">
      <div className="wi-sec-head">
        <div>
          <p className="engrave">Leader Cuts</p>
          <p className="sub">{paths.length ? "Keys that reach this bench." : "No key reaches this bench yet."}</p>
        </div>
        {!giving && (
          <button type="button" className="btn sm" disabled={!config} onClick={() => {
            setGiving(true);
            setLeaderId(leader?.id ?? null);
            setMenu("[]");
            setMode("activate");
          }}>
            <Icon name="key" />
            Add to Leader Cuts
          </button>
        )}
      </div>
      {paths.length > 0 && (
        <div className="lc-paths">
          {paths.map((found) => (
            <div className="lc-path" key={`${found.leader.id}-${found.keys.join("")}`}>
              <kbd className="kc sm">{keyLabel(found.leader.trigger.key, platform)}</kbd>
              <span className="faint">then</span>
              {found.keys.map((key, i) => <kbd key={i} className="kc sm">{keyText(key, platform)}</kbd>)}
              <span>{found.mode === "restore" ? "rearranges its windows" : found.mode === "switch" ? "switches to it" : "launches it"}</span>
              <button type="button" className="link-btn" onClick={() => onShowLeader({ leaderId: found.leader.id, keys: found.keys })}>Show</button>
            </div>
          ))}
        </div>
      )}
      {giving && !leader && (
        <div className="give">
          <p className="small">You have no leaders yet. Add one in Leader Cuts, then give this bench a key.</p>
          <div className="row">
            <button type="button" className="btn sm" onClick={() => onShowLeader({ leaderId: null })}>Go to Leader Cuts</button>
            <button type="button" className="btn sm ghost" onClick={() => setGiving(false)}>Cancel</button>
          </div>
        </div>
      )}
      {giving && leader && (
        <div className="give">
          <div className="row">
            <div className="field">
              <span className="label">Leader</span>
              <Segmented
                label="Leader"
                size="sm"
                value={leader.id}
                options={leaders.map((l) => ({ value: l.id, label: `${l.name} · ${keyLabel(l.trigger.key, platform)}` }))}
                onChange={(id) => {
                  setLeaderId(id);
                  setMenu("[]");
                }}
              />
            </div>
            <div className="field">
              <label htmlFor={`give-menu-${profile.id}`}>Menu</label>
              <select id={`give-menu-${profile.id}`} value={menu} onChange={(e) => setMenu(e.target.value)}>
                {menusOf(leader.items).map((m) => <option key={JSON.stringify(m.path)} value={JSON.stringify(m.path)}>{m.label}</option>)}
              </select>
            </div>
            <div className="field">
              <span className="label">Key does</span>
              <Segmented
                label="Key does"
                size="sm"
                value={mode}
                onChange={setMode}
                options={[
                  { value: "activate", label: "Launch" },
                  { value: "switch", label: "Switch" },
                  ...(rearrange ? [{ value: "restore" as const, label: "Rearrange" }] : []),
                ]}
              />
            </div>
          </div>
          <div className="field">
            <span className="label">Pick a free key{suggestion ? ` · ${suggestion} is suggested` : ""}</span>
            <div className="minikb">
              {ROWS.map((row) => (
                <div className="r" key={row}>
                  {[...row].map((key) => {
                    const used = level.find((item) => item.key === key);
                    return used ? (
                      <button key={key} type="button" className="mk taken" disabled title={`${key} · ${used.type === "action" ? used.action.label : used.label}`}>{key}</button>
                    ) : (
                      <button key={key} type="button" className={`mk free${key === suggestion ? " sugg" : ""}`} aria-label={`Use ${key}`} onClick={() => give(key)}>{key}</button>
                    );
                  })}
                </div>
              ))}
            </div>
          </div>
          <div className="row spread">
            <span className="faint small">Then press {keyLabel(leader.trigger.key, platform)}{path.length ? `, ${path.map((k) => keyText(k, platform)).join(", ")}` : ""} and the key.</span>
            <button type="button" className="btn sm ghost" onClick={() => setGiving(false)}>Cancel</button>
          </div>
        </div>
      )}
    </section>
  );
}
