import { useEffect, useRef, useState } from "react";
import FileText from "../app/FileText";
import { Icon } from "../app/icons";
import { useHost } from "../app/platform";
import { useToast } from "../app/toast";
import type { LeaderFocus } from "../leader/LeaderPage";
import { useLeaders } from "../leader/useLeaders";
import { workspacePaths } from "../leader/triggers";
import type { Activation, AppRule, Displays, Profile } from "./api";
import { Adder, AddMenu } from "./AddItem";
import { WorkspacePicker } from "./Destinations";
import type { Health } from "./health";
import Items from "./Items";
import Plate from "./Plate";
import { appsOf, canRearrange, duplicateName, metaLine, removeProfileItem, toggleProfileRerun, type AddKind } from "./profile";
import RunProgress from "./RunProgress";
import { Activity, LeaderCutsSection, WindowsSection } from "./Sections";
import type { SaveState } from "./useWorkspaces";

interface Props {
  profile: Profile;
  profiles: Profile[];
  displays: Displays | null;
  deskNames?: string[] | null;
  excludeRules?: AppRule[];
  save: SaveState;
  health: (item: Profile["items"][number]) => Health;
  activation: Activation | null;
  /** A launch or rearrange is running anywhere. */
  running: boolean;
  busy: boolean;
  arrive: boolean;
  suggestion: { name: string; add: () => void; dismiss: () => void } | null;
  activityVersion: number;
  onChange: (profile: Profile, options?: { quiet?: boolean }) => void;
  onLaunch: () => void;
  onSwitch: () => void;
  onRearrange: () => void;
  onCancel: () => void;
  onDoneRun: () => void;
  onDuplicate: () => void;
  onDelete: () => void;
  onAdjust: () => void;
  onShowLeader: (focus: LeaderFocus) => void;
}

function saveText(save: SaveState): { text: string; bad: boolean } {
  switch (save.state) {
    case "saved":
      return { text: "changes save as you go", bad: false };
    case "saving":
      return { text: "saving…", bad: false };
    case "waiting":
      return { text: `not saved yet: ${save.problem}`, bad: true };
    case "failed":
      return { text: `not saved: ${save.message}`, bad: true };
  }
}

/** The selected workspace, maintained in place: changes save as you go. */
export default function Inspector(props: Props) {
  const { profile, profiles, displays, save, activation, running, busy, arrive, suggestion } = props;
  const { platform, wayland } = useHost();
  const { config } = useLeaders();
  const toast = useToast();
  const [renaming, setRenaming] = useState(false);
  const [name, setName] = useState(profile.name);
  const [menu, setMenu] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const [adding, setAdding] = useState<AddKind | null>(null);
  const nameInput = useRef<HTMLInputElement>(null);
  const duplicate = duplicateName(profiles, name, profile.id);
  const status = saveText(save);
  const mine = activation && activation.profileName === profile.name ? activation : null;
  const keys = workspacePaths(config?.leaders ?? [], profile.id);

  useEffect(() => {
    if (renaming) nameInput.current?.select();
  }, [renaming]);

  const commitName = () => {
    const next = name.trim();
    if (!next || duplicate) return;
    setRenaming(false);
    if (next !== profile.name) props.onChange({ ...profile, name: next });
  };

  return (
    <div className={`wi${arrive ? " arrive" : ""}`}>
      <header className="wi-head">
        <Plate profile={profile} size="lg" />
        <div style={{ minWidth: 0 }}>
          {renaming ? (
            <div className="field">
              <input
                ref={nameInput}
                type="text"
                className="wi-name-in"
                aria-label="Bench name"
                aria-invalid={duplicate || !name.trim()}
                value={name}
                maxLength={60}
                autoComplete="off"
                onChange={(e) => setName(e.target.value)}
                onBlur={commitName}
                onKeyDown={(e) => {
                  if (e.key === "Enter") commitName();
                  if (e.key === "Escape") {
                    e.stopPropagation();
                    setName(profile.name);
                    setRenaming(false);
                  }
                }}
              />
              {duplicate && <p className="msg bad" role="alert">Another bench is called {name.trim()}. Choose another name.</p>}
              {!name.trim() && <p className="msg bad" role="alert">Give the bench a name.</p>}
            </div>
          ) : (
            <h1 style={{ margin: 0, fontSize: "inherit" }}>
              <button type="button" className="wi-name" title="Rename" aria-label={`${profile.name}. Rename`} onClick={() => {
                setName(profile.name);
                setRenaming(true);
              }}>
                <span>{profile.name}</span>
                <Icon name="edit" />
              </button>
            </h1>
          )}
          <p className="wi-meta" role="status">
            {metaLine(profile, platform, wayland)} · <span className={status.bad ? "bad" : ""}><FileText text={status.text} /></span>
          </p>
        </div>
      </header>
      <div className="wi-actions">
        <button type="button" className="btn ink" disabled={running || busy || !profile.items.length} onClick={props.onLaunch}>
          <Icon name="play" />
          Launch
        </button>
        <button type="button" className="btn" disabled={running || busy || !profile.items.length} title="Open missing apps without moving open windows" onClick={props.onSwitch}>
          <Icon name="launch" />
          Switch
        </button>
        {canRearrange(profile, platform, wayland) && (
          <button type="button" className="btn" disabled={running || busy} title="Move open windows back into place" onClick={props.onRearrange}>
            <Icon name="rearrange" />
            Rearrange windows
          </button>
        )}
        <button type="button" className="icon-btn" aria-haspopup="menu" aria-expanded={menu} aria-label={`More for ${profile.name}`} onClick={() => setMenu(!menu)}>
          <Icon name="more" />
        </button>
        {menu && (
          <div className="pop" role="menu" onKeyDown={(e) => e.key === "Escape" && setMenu(false)}>
            <button type="button" role="menuitem" onClick={() => {
              setMenu(false);
              props.onDuplicate();
            }}>
              <Icon name="copy" />
              Duplicate
            </button>
            <hr />
            <button type="button" role="menuitem" className="danger" onClick={() => {
              setMenu(false);
              setDeleting(true);
            }}>
              <Icon name="trash" />
              Delete…
            </button>
          </div>
        )}
      </div>
      {deleting && (
        <div className="confirm" role="alert">
          <p>Delete <b>{profile.name}</b>? {keys.length ? "Its Leader Cuts keys stop working." : "This can't be undone."}</p>
          <button type="button" className="btn sm danger" onClick={props.onDelete}>Delete</button>
          <button type="button" className="btn sm" autoFocus onClick={() => setDeleting(false)}>Keep</button>
        </div>
      )}
      {mine && <RunProgress activation={mine} busy={busy} onCancel={props.onCancel} onDone={props.onDoneRun} />}
      {suggestion && (
        <div className="nudge">
          <Icon name="bulb" />
          <span><b>{suggestion.name}</b> is open but isn't in this bench.</span>
          <button type="button" className="btn sm" onClick={suggestion.add}><Icon name="plus" />Add it</button>
          <button type="button" className="icon-btn" aria-label="Dismiss suggestion" onClick={suggestion.dismiss}><Icon name="x" /></button>
        </div>
      )}
      <section className="wi-sec" aria-label="What opens">
        <div className="wi-sec-head">
          <div>
            <p className="engrave">What opens<span className="count">{profile.items.length}</span></p>
            <p className="sub">In this order. Drag a handle to change it.</p>
          </div>
          <AddMenu onChoose={setAdding} />
        </div>
        {adding && (
          <Adder
            kind={adding}
            taken={appsOf(profile.items, platform)}
            onClose={() => setAdding(null)}
            onAdd={(item) => {
              props.onChange({ ...profile, items: [...profile.items, item] });
              setAdding(null);
              toast(`Added ${item.label} to ${profile.name}`);
            }}
          />
        )}
        <Items
          items={profile.items}
          health={props.health}
          rerunOnSwitch={profile.rerunOnSwitch}
          onChange={(items, options) => props.onChange({ ...profile, items }, options)}
          onToggleRerun={(itemId, enabled) => props.onChange(toggleProfileRerun(profile, itemId, enabled))}
          onRemove={(item) => {
            props.onChange(removeProfileItem(profile, item.id));
            toast(`Removed ${item.label}`, "info");
          }}
        />
      </section>
      <div className="wi-sec">
        <WorkspacePicker label="Landing workspace" empty="No landing workspace" names={props.deskNames ?? null} value={profile.landingDesk}
          onChange={(landingDesk) => props.onChange({ ...profile, landingDesk })} />
      </div>
      <WindowsSection profile={profile} displays={displays} deskNames={props.deskNames} excludeRules={props.excludeRules} onChange={props.onChange} onAdjust={props.onAdjust} />
      <LeaderCutsSection profile={profile} onShowLeader={props.onShowLeader} />
      <Activity profileId={profile.id} version={props.activityVersion} />
    </div>
  );
}
