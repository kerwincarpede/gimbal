import { useEffect, useRef, useState, type CSSProperties } from "react";
import { Icon } from "../app/icons";
import HyperMark from "../app/HyperMark";
import { keyLabel } from "../app/keys";
import { useHost } from "../app/platform";
import { useToast } from "../app/toast";
import { useWorkspaces } from "../workspace/useWorkspaces";
import { IDEAS, ideaItems, ideaKeys, type IdeaName } from "./ideas";
import { ItemSettings } from "./Inspector";
import { useBand } from "./band";
import BandSplit from "./BandSplit";
import PanelRow from "./PanelRow";
import HyperDialog from "./HyperDialog";
import { hyperAttentionReason, hyperConfigFromStatus, hyperKeyCap, hyperSummary } from "./hyperOptions";
import KeyboardMap from "./KeyboardMap";
import LeaderDialog from "./LeaderDialog";
import { useKeyClipboard } from "./clipboard";
import { freeKeyFor, insertAt, itemAt, labelOf, moveTo, newItem, pasteKey, pasted, rekey, removeAt, updateAt, type Kind } from "./keymap";
import { keyText } from "./menuKeys";
import MenuTree, { type Drop } from "./MenuTree";
import { itemsAt } from "./navigation";
import { capsLockTapStatusProblem, conflicts, countItems, leaderSummary, triggerPhrase } from "./triggers";
import { canonicalLeader, newLeader, type Leader, type MenuItem } from "./types";
import SaveStatus from "./SaveStatus";
import { useAutosave } from "./useAutosave";
import { useLeaders } from "./useLeaders";
import CodeEditor from "../runtime/CodeEditor";
import FileText from "../app/FileText";
import "./leader.css";

/** Where to open Leader Cuts: a leader, and optionally an item by its keys. */
export interface LeaderFocus {
  leaderId: string | null;
  keys?: string[];
}

const ADD_KINDS: { kind: Kind; title: string; text: string; icon: "app" | "launch" | "menu" }[] = [
  { kind: "app", title: "Action", text: "Opens an app, folder or website, or runs a command", icon: "app" },
  { kind: "launch", title: "Bench", text: "Launches, switches, goes back or rearranges windows", icon: "launch" },
  { kind: "menu", title: "Menu", text: "Holds more items behind one key", icon: "menu" },
];

/** Leader Cuts: leaders and the keyboard map on top, the menu tree and the inspector below. */
export default function LeaderPage({ focus }: { focus: LeaderFocus | null }) {
  const { platform, wayland } = useHost();
  const { config, saved, status, edit, dirty, recoveredFrom, error } = useLeaders();
  // A broken leaders.toml refuses every save, so drafts cannot settle; fixing
  // the file as code is the way out.
  const broken = !!recoveredFrom || !!error?.includes("Nimble saves nothing");
  const [asCode, setAsCode] = useState(false);
  const { profiles } = useWorkspaces();
  const toast = useToast();
  const [autosave] = useAutosave();
  const band = useBand();
  const leaders = config?.leaders ?? [];
  const [leaderId, setLeaderId] = useState<string | null>(focus?.leaderId ?? null);
  const [selected, setSelected] = useState<string[] | "root">(focus?.keys ?? "root");
  const [level, setLevel] = useState<string[]>(focus?.keys?.slice(0, -1) ?? []);
  const [direction, setDirection] = useState(0);
  const [adding, setAdding] = useState<string | null>(null);
  const [addOpen, setAddOpen] = useState(false);
  const [collapsed, setCollapsed] = useState<Set<string>>(new Set());
  const [dialog, setDialog] = useState<{ mode: "add" | "edit"; leader: Leader; focus: "name" | "key" } | null>(null);
  const [hyperOpen, setHyperOpen] = useState(false);
  const [clipboard, setClipboard] = useKeyClipboard();
  const addRoot = useRef<HTMLDivElement>(null);
  const leader = leaders.find(({ id }) => id === leaderId) ?? leaders[0] ?? null;
  const clashing = conflicts(leaders);
  const hyperLeader = leaders.find((other) => other.trigger.mode === "hyper");
  const isHyper = leader?.trigger.mode === "hyper";

  useEffect(() => {
    if (!addOpen) return;
    const close = (event: MouseEvent) => {
      if (!addRoot.current?.contains(event.target as Node)) setAddOpen(false);
    };
    document.addEventListener("mousedown", close);
    return () => document.removeEventListener("mousedown", close);
  }, [addOpen]);

  // ⌫ goes up a level on the map, unless the user is typing or recording a key.
  const depth = useRef(0);
  useEffect(() => {
    depth.current = level.length;
  }, [level]);
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      const target = event.target instanceof Element ? event.target : null;
      if (event.key !== "Backspace" || !depth.current || target?.closest("input, textarea, select, .kc.lg, .kc.xl, .dlg")) return;
      event.preventDefault();
      setDirection(-1);
      setAdding(null);
      setLevel((current) => current.slice(0, -1));
      setSelected((current) => (current === "root" || current.length <= 1 ? "root" : current.slice(0, -1)));
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  if (!config) return <p className="loading" role="status">Loading Leader Cuts…</p>;

  const setLeader = (next: Leader) => edit({ leaders: leaders.map((l) => (l.id === next.id ? next : l)) });
  const setItems = (items: MenuItem[]) => leader && setLeader({ ...leader, items });
  const goTo = (path: string[]) => {
    setDirection(path.length > level.length ? 1 : path.length < level.length ? -1 : 0);
    setLevel(path);
    setAdding(null);
    setCollapsed((before) => {
      const next = new Set(before);
      path.forEach((_, i) => next.delete(JSON.stringify(path.slice(0, i + 1))));
      return next;
    });
    if (selected === "root" || selected.slice(0, -1).join(" ") !== path.join(" ")) setSelected(path.length ? path : "root");
  };
  const select = (path: string[] | "root") => {
    setAdding(null);
    setSelected(path);
    if (path === "root") return;
    const parent = path.slice(0, -1);
    if (parent.join(" ") !== level.join(" ")) {
      setDirection(parent.length > level.length ? 1 : -1);
      setLevel(parent);
    }
  };
  const chooseLeader = (id: string) => {
    setLeaderId(id);
    setSelected("root");
    setLevel([]);
    setAdding(null);
    setDirection(1);
  };
  const chooseHyper = () => {
    setHyperOpen(false);
    if (hyperLeader) {
      chooseLeader(hyperLeader.id);
    } else {
      const next = newLeader("Hyper shortcuts", { key: "Hyper", mode: "hyper" });
      edit({ leaders: [...leaders, next] });
      chooseLeader(next.id);
    }
  };
  const addLeader = () => setDialog({ mode: "add", leader: newLeader(`Leader ${leaders.length + 1}`), focus: "name" });
  const editLeader = (which: Leader, focus: "name" | "key" = "name") => {
    if (which.trigger.mode === "hyper") {
      if (status?.hyper?.supported && !wayland) setHyperOpen(true);
    }
    else setDialog({ mode: "edit", leader: which, focus });
  };
  const confirmLeader = (next: Leader) => {
    const normalizedNext = canonicalLeader(next);
    if (dialog?.mode === "add") {
      edit({ leaders: [...leaders, normalizedNext] });
      chooseLeader(normalizedNext.id);
      toast(autosave ? `Added ${normalizedNext.name}.` : `Added ${normalizedNext.name}. Save to keep it.`, "info");
    } else {
      // Only the dialogue's own fields: the menu may have changed underneath
      // it, such as by a reload after an outside edit.
      const current = leaders.find(({ id }) => id === next.id);
      if (!current) {
        toast(`${dialog?.leader.name || "This leader"} was removed outside Nimble, so your changes to it weren't kept.`, "warn");
      } else {
        const currentDescription = current.description?.trim() || undefined;
        const changed =
          current.name !== normalizedNext.name
          || currentDescription !== normalizedNext.description
          || current.trigger.key !== normalizedNext.trigger.key
          || current.trigger.mode !== normalizedNext.trigger.mode
          || current.trigger.holdMs !== normalizedNext.trigger.holdMs
          || current.helpMode !== normalizedNext.helpMode
          || current.helpDelayMs !== normalizedNext.helpDelayMs;
        if (changed) {
          setLeader(canonicalLeader({ ...normalizedNext, items: current.items }));
        }
      }
    }
    setDialog(null);
  };
  const removeLeader = (which: Leader) => {
    edit({ leaders: leaders.filter(({ id }) => id !== which.id) });
    setDialog(null);
    if (which.id === leader?.id) {
      setLeaderId(null);
      setSelected("root");
      setLevel([]);
    }
    toast(autosave ? `Removed ${which.name}.` : `Removed ${which.name}. Save to keep it removed.`, "info");
  };
  const addItem = (kind: Kind, key?: string) => {
    if (!leader) return;
    const menu = selected !== "root" && itemAt(leader.items, selected)?.type === "submenu" ? selected : level;
    const siblings = itemsAt(leader.items, menu) ?? [];
    const free = key ?? freeKeyFor(siblings);
    if (!free) {
      toast("This menu has no free key. Change a key or add a menu.", "warn");
      return;
    }
    setItems(insertAt(leader.items, menu, newItem(kind, free, platform)));
    setLevel(menu);
    setSelected([...menu, free]);
    setAdding(null);
    setAddOpen(false);
  };
  const move = (from: string[], drop: Drop) => {
    if (!leader) return;
    const moved = moveTo(leader.items, from, drop.menu, drop.index);
    if (!moved) return;
    setItems(moved.items);
    if (selected !== "root" && selected.join(" ") === from.join(" ")) select(moved.path);
  };
  /** Deletes the item on `key` in the map's menu, leaving the selection on its menu. */
  const deleteKey = (key: string) => {
    if (!leader) return;
    const [items, removed] = removeAt(leader.items, [...level, key]);
    if (!removed) return;
    setItems(items);
    setSelected(level.length ? level : "root");
    toast(autosave ? `Deleted ${labelOf(removed)}.` : `Deleted ${labelOf(removed)}. Save to keep it deleted.`, "info");
  };
  const copyKey = (key: string, cut = false) => {
    if (!leader) return;
    const item = itemAt(leader.items, [...level, key]);
    if (!item) return;
    setClipboard(item);
    if (cut) {
      setItems(removeAt(leader.items, [...level, key])[0]);
      setSelected(level.length ? level : "root");
      toast(`Cut ${labelOf(item)}. Right-click a key and choose Paste to put it there.`, "info");
    } else {
      toast(`Copied ${labelOf(item)}.`, "info");
    }
  };
  /** Pastes the clipboard on `key` in the map's menu, replacing what is there, or on its own key or a free one. */
  const pasteKeyAt = (key: string | null) => {
    if (!leader || !clipboard) return;
    const siblings = itemsAt(leader.items, level) ?? [];
    const replaced = key ? siblings.find((item) => item.key === key) : undefined;
    if (key && replaced) {
      setItems(updateAt(leader.items, [...level, key], pasted(clipboard, key)));
      setSelected([...level, key]);
      setAdding(null);
      toast(`Replaced ${labelOf(replaced)} with ${labelOf(clipboard)}.`, "info");
      return;
    }
    const free = pasteKey(siblings, clipboard, key);
    if (!free) {
      toast("This menu has no free key. Change a key or add a menu.", "warn");
      return;
    }
    setItems(insertAt(leader.items, level, pasted(clipboard, free)));
    setSelected([...level, free]);
    setAdding(null);
    toast(`Pasted ${labelOf(clipboard)} on ${keyText(free, platform)}.`, "info");
  };
  const moveKey = (from: string, to: string) => {
    if (!leader) return;
    const moved = rekey(leader.items, level, from, to);
    if (!moved) return;
    const item = itemAt(leader.items, [...level, from]);
    setItems(moved.items);
    setSelected([...level, to]);
    if (item) {
      toast(moved.swapped
        ? `Swapped ${labelOf(item)} and ${labelOf(moved.swapped)}.`
        : `Moved ${labelOf(item)} to ${keyText(to, platform)}.`, "info");
    }
  };
  const fill = (idea: IdeaName) => {
    if (!leader) return;
    const items = ideaItems(idea, profiles, platform, wayland);
    const title = IDEAS.find(({ name }) => name === idea)?.title ?? leader.name;
    const generic = /^(Untitled|Leader \d+)$/.test(leader.name);
    setLeader({ ...leader, items, name: generic ? title : leader.name });
    setSelected(items[0] ? [items[0].key] : "root");
    setLevel([]);
    setDirection(1);
    toast(`${generic ? title : leader.name} filled with ${items.length} key${items.length === 1 ? "" : "s"}. Change any of them${autosave ? "" : ", then save"}.`);
  };

  const selectedItem = leader && selected !== "root" ? itemAt(leader.items, selected) : undefined;
  const levelItems = leader ? itemsAt(leader.items, level) ?? [] : [];
  const savedOf = (id: string | undefined) => saved?.leaders.find((other) => other.id === id) ?? null;
  const target = selectedItem?.type === "submenu" ? selectedItem.label : level.length && leader ? labelOf(itemAt(leader.items, level) as MenuItem) : null;

  const hyperSupported = !wayland && !!status?.hyper?.supported;
  const hyperConfigured = hyperSupported && !!status?.hyper?.enabled;
  // The Hyper key's own settings, shown on the Hyper shortcuts row rather than a card of their own.
  const hyperKey = hyperConfigured && status?.hyper ? {
    cap: hyperKeyCap(hyperConfigFromStatus(status.hyper).key, platform),
    summary: hyperSummary(status.hyper, platform),
    attention: hyperAttentionReason(status.hyper, status.nativeInput, platform),
  } : null;
  const hyperLine = (count: number) => `${hyperKey ? `${hyperKey.cap} · ` : ""}${count ? `${count} shortcut${count === 1 ? "" : "s"}` : "No shortcuts yet"}`;

  return (
    <div className="lc" style={{ "--band": band.value } as CSSProperties}>
      <PanelRow panel="leaders" first={
        <aside className="lc-left" aria-label="Leaders">
          <div className="lp-head">
            <h1>Leader Cuts</h1>
            <button type="button" className="btn sm" disabled={dirty && !broken} title={dirty && !broken ? "Wait for your changes to save first" : undefined} onClick={() => setAsCode(true)}>Edit as code</button>
          </div>
          {asCode && <CodeEditor file="leaders" onClose={() => setAsCode(false)} />}
          <p className="lp-sub">Each leader is a key that opens its own menu. {hyperSupported && "Hold Hyper with a key to run a shortcut."}</p>
          {recoveredFrom && <p className="notice warn file-notice" role="status"><Icon name="warn" /><span>Opened the last good copy of your configuration. <FileText text={recoveredFrom} /></span></p>}
          {(leaders.length > 0 || hyperConfigured) && (
            <div className="leaders-stack">
              <ul className="leaders" aria-label="Leaders">
                {leaders.map((other, i) => {
                  const problem = capsLockTapStatusProblem(other.trigger, platform, wayland, status);
                  const active = other.trigger.mode === "hyper" ? status?.hyper?.active : !!other.trigger.key && !problem;
                  return (
                    <li key={other.id} className={`ldr-row${other.id === leader?.id ? " on" : ""}`} style={{ "--i": i } as CSSProperties}>
                      <button type="button" className={`ldr${other.id === leader?.id ? " sel" : ""}`} aria-current={other.id === leader?.id} onClick={() => chooseLeader(other.id)}>
                        <kbd className={`kc sm${other.trigger.mode === "hyper" ? " hyper-keycap" : other.trigger.key ? "" : " empty"}`}>{other.trigger.mode === "hyper" ? <HyperMark size={24} /> : other.trigger.key ? keyLabel(other.trigger.key, platform) : "—"}</kbd>
                        <span className="ldr-txt">
                          <b>{other.name || "Unnamed"}</b>
                          {other.description?.trim() && (
                            <span className="ldr-desc" title={other.description.trim()}>{other.description.trim()}</span>
                          )}
                          {other.trigger.mode === "hyper" ? (
                            <small title={hyperKey ? `Hyper key: ${hyperKey.cap} · ${hyperKey.summary}` : undefined}>{hyperLine(countItems(other.items))}</small>
                          ) : (
                            <small>{other.trigger.key ? leaderSummary(other) : `No key yet · ${countItems(other.items) ? `${countItems(other.items)} item${countItems(other.items) === 1 ? "" : "s"}` : "empty"}`}</small>
                          )}
                          {other.trigger.mode === "hyper" && (hyperKey?.attention || !status?.hyper?.active) && (
                            <span className="ldr-desc ldr-warn">{hyperKey?.attention ?? status?.hyper?.error ?? "Hyper is not active on this computer. Your shortcuts are kept."}</span>
                          )}
                          {problem && <span className="ldr-desc ldr-warn">{problem}</span>}
                          {other.trigger.mode === "hyper" && status?.error && (
                            <span className="ldr-err" role="alert">{status.error}</span>
                          )}
                        </span>
                        {clashing.has(other.id) ? (
                          <span className="wi-warn" title="Another leader uses the same key" aria-label="Another leader uses the same key"><Icon name="warn" /></span>
                        ) : other.trigger.mode === "hyper" && hyperKey?.attention ? (
                          <span className="wi-warn" title={hyperKey.attention} aria-label="Hyper key needs attention"><Icon name="warn" /></span>
                        ) : (
                          <span className={`live${active ? "" : " off"}`} title={problem ?? (other.trigger.mode === "hyper" && active ? "Hyper key is active" : undefined)} />
                        )}
                      </button>
                      {other.trigger.mode === "hyper" ? (
                        hyperSupported && <button type="button" className="icon-btn ldr-edit" aria-label="Configure Hyper key" title="Configure Hyper key" onClick={() => setHyperOpen(true)}>
                          <Icon name="gear" />
                        </button>
                      ) : (
                        <button type="button" className="icon-btn ldr-edit" aria-label={`Edit ${other.name || "unnamed leader"}`} title="Edit leader" onClick={() => editLeader(other)}>
                          <Icon name="edit" />
                        </button>
                      )}
                    </li>
                  );
                })}
                {hyperConfigured && !hyperLeader && (
                  <li className="ldr-row">
                    <button type="button" className="ldr" aria-label="Hyper shortcuts, no shortcuts yet. Click to assign keys." onClick={chooseHyper}>
                      <kbd className="kc sm hyper-keycap"><HyperMark size={24} /></kbd>
                      <span className="ldr-txt">
                        <b>Hyper shortcuts</b>
                        <small title={hyperKey ? `Hyper key: ${hyperKey.cap} · ${hyperKey.summary}` : undefined}>{hyperLine(0)}</small>
                        {hyperKey?.attention && <span className="ldr-desc ldr-warn">{hyperKey.attention}</span>}
                      </span>
                      {hyperKey?.attention ? (
                        <span className="wi-warn" title={hyperKey.attention} aria-label="Hyper key needs attention"><Icon name="warn" /></span>
                      ) : (
                        <span className="live" title="Hyper key is active" />
                      )}
                    </button>
                    <button type="button" className="icon-btn ldr-edit" aria-label="Configure Hyper key" title="Configure Hyper key" onClick={() => setHyperOpen(true)}>
                      <Icon name="gear" />
                    </button>
                  </li>
                )}
              </ul>
            </div>
          )}
          <div><button type="button" className="btn sm" onClick={addLeader}><Icon name="plus" />Add leader</button></div>
          {hyperSupported && !hyperConfigured && !hyperLeader && (
            <div><button type="button" className="btn sm" onClick={() => setHyperOpen(true)}>Configure Hyper key</button></div>
          )}
          <SaveStatus />
        </aside>
      } second={
        <section className="lc-centre" aria-label="Keyboard map">
          {leader ? (
            <KeyboardMap
              leader={leader}
              leaders={leaders}
              path={level}
              selectedKey={selected !== "root" && selected.slice(0, -1).join(" ") === level.join(" ") ? selected[selected.length - 1] : null}
              adding={adding}
              direction={direction}
              onPath={goTo}
              onSelect={(key) => select([...level, key])}
              onOpen={(key) => goTo([...level, key])}
              onFree={setAdding}
              onAdd={(key, kind) => addItem(kind, key)}
              onLeader={chooseLeader}
              onHyper={hyperConfigured ? chooseHyper : undefined}
              hyper={hyperConfigured ? (status?.hyper?.key ?? "capsLock") : false}
              hyperIncludeShift={status?.hyper?.includeShift ?? true}
              clipboard={clipboard}
              onCopy={(key) => copyKey(key)}
              onCut={(key) => copyKey(key, true)}
              onPaste={pasteKeyAt}
              onDelete={deleteKey}
              onMoveKey={moveKey}
            />
          ) : (
            <div className="insp-ph">
              <Icon name="key" />
              <b>No leaders yet</b>
              <span>A leader is a key, such as {platform === "macos" ? "Right ⌘" : "Ctrl+Alt+Space"}, that opens a menu of your own. Choose Add leader to make one.</span>
            </div>
          )}
        </section>
      } />
      {leader && <BandSplit band={band} />}
      {leader && (
        <PanelRow panel="inspector" first={
          <section className="lc-tree" aria-label="Menu tree">
            <div className="tree-head">
              <p className="engrave">{leader.name}{isHyper ? "" : " menu"}{leader.items.length > 0 && <span className="count">{countItems(leader.items)}</span>}</p>
              <div className="add-menu" ref={addRoot}>
                <button type="button" className="btn sm" aria-haspopup="menu" aria-expanded={addOpen} onClick={() => setAddOpen(!addOpen)}>
                  <Icon name="plus" />
                  Add{target ? ` to ${target}` : ""}
                </button>
                {addOpen && (
                  <div className="add-pop" role="menu" onKeyDown={(e) => e.key === "Escape" && setAddOpen(false)}>
                    {ADD_KINDS.map(({ kind, title, text, icon }) => (
                      <button key={kind} type="button" role="menuitem" onClick={() => addItem(kind)}>
                        <Icon name={icon} />
                        <b>{title}</b>
                        <small>{text}</small>
                      </button>
                    ))}
                  </div>
                )}
              </div>
            </div>
            <MenuTree
              leader={leader}
              hyperKey={hyperKey?.cap}
              profiles={profiles}
              selected={selected}
              collapsed={collapsed}
              onSelect={(path) => {
                select(path);
                if (path === "root" && !isHyper) editLeader(leader, "key");
              }}
              onMove={move}
              onToggle={(path) => setCollapsed((before) => {
                const next = new Set(before);
                const id = JSON.stringify(path);
                if (!next.delete(id)) next.add(id);
                return next;
              })}
            />
            {!leader.items.length && (
              <div className="ideas">
                <div>
                  <h2>{isHyper ? "What should Hyper do?" : `What should ${leader.trigger.key ? triggerPhrase(leader.trigger, platform) : leader.name} do?`}</h2>
                  <p className="sub">{isHyper ? "Click a dashed key on the map to assign a Hyper shortcut. Hold Hyper and press that key to run its action. A menu opens for the next key." : "This leader's menu is empty. Pick a starting point and change any key afterwards, or click a dashed key on the map to start from scratch."}</p>
                </div>
                {!isHyper && <div className="idea-grid">
                  {IDEAS.map((idea) => (
                    <button key={idea.name} type="button" className="idea" disabled={idea.name === "workspaces" && !profiles.length} onClick={() => fill(idea.name)}>
                      <span className="ihd"><span className={`tyb ty-${idea.icon === "launch" ? "launch" : idea.icon === "folder" ? "folder" : "url"}`}><Icon name={idea.icon} /></span><b>{idea.title}</b></span>
                      <small>{idea.name === "workspaces" && !profiles.length ? "Make a bench first, then give each one a key here." : idea.text}</small>
                      <span className="ikeys">{ideaKeys(idea.name, profiles, platform, wayland).map((key, i) => <kbd key={i} className="kc xs">{key}</kbd>)}</span>
                    </button>
                  ))}
                </div>}
              </div>
            )}
          </section>
        } second={
          <aside className="lc-insp" aria-label="Inspector">
            {selected !== "root" && selectedItem ? (
              <ItemSettings
                key={`${leader.id}-${selected.join(" ")}`}
                item={selectedItem}
                path={selected}
                leader={leader}
                siblings={itemsAt(leader.items, selected.slice(0, -1)) ?? []}
                profiles={profiles}
                onChange={(next) => {
                  setItems(updateAt(leader.items, selected, next));
                  if (next.key !== selectedItem.key) setSelected([...selected.slice(0, -1), next.key]);
                }}
                onDelete={() => {
                  setItems(removeAt(leader.items, selected)[0]);
                  setSelected(level.length ? level : "root");
                  toast(autosave ? `Deleted ${labelOf(selectedItem)}.` : `Deleted ${labelOf(selectedItem)}. Save to keep it deleted.`, "info");
                }}
                onOpen={() => goTo(selected)}
              />
            ) : (
              <div className="insp-ph">
                <Icon name="key" />
                <b>Pick a key</b>
                <span>Choose a coloured key on the map or an item in the tree to change it. A dashed key adds something new.</span>
                {levelItems.length === 0 && level.length > 0 && <span>This menu is empty.</span>}
              </div>
            )}
          </aside>
        } />
      )}
      {hyperOpen && hyperSupported && status?.hyper && <HyperDialog hyper={status.hyper} nativeInput={status.nativeInput} leaders={leaders} onClose={() => setHyperOpen(false)} />}
      {dialog && (
        <LeaderDialog
          key={`${dialog.mode}-${dialog.leader.id}`}
          mode={dialog.mode}
          leader={dialog.leader}
          leaders={leaders}
          status={status}
          savedLeader={dialog.mode === "edit" ? savedOf(dialog.leader.id) : null}
          focus={dialog.focus}
          onConfirm={confirmLeader}
          onRemove={() => removeLeader(dialog.leader)}
          onClose={() => setDialog(null)}
        />
      )}
    </div>
  );
}
