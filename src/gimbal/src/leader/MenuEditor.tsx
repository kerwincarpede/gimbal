import { useState, type KeyboardEvent } from "react";
import ActionEditor from "./ActionEditor";
import WorkspaceEditor from "./WorkspaceEditor";
import type { Profile } from "../workspace/api";
import { unavailableTargets, type Platform } from "../runtime/types";
import { breadcrumbs, isModifierKey, itemLabel, itemsAt, menuProblem, step } from "./navigation";
import { duplicateItem, freeKey, isBelow, newActionId, replaceAt } from "./tree";
import { destinations } from "./triggers";
import type { LeaderConfig, MenuItem } from "./types";

interface Props {
  config: LeaderConfig;
  /** Saved workspace profiles for workspace actions, or null when unknown. */
  profiles?: Profile[] | null;
  /** The platform Gimbal runs on, for workspace restore hints. */
  hostPlatform?: Platform | null;
  onChange: (config: LeaderConfig) => void;
}

/** Builds and edits the leader menu tree without any JSON. */
export default function MenuEditor({ config, profiles = null, hostPlatform = null, onChange }: Props) {
  const [path, setPath] = useState<string[]>([]);
  const [selected, setSelected] = useState<number | null>(null);
  const [moveTo, setMoveTo] = useState("");
  const [editProblem, setEditProblem] = useState<string | null>(null);
  const [preview, setPreview] = useState<{ path: string[]; message: string } | null>(null);
  // The platform tab stays where the user left it when another action is picked.
  const [platform, setPlatform] = useState<Platform>("macos");
  const items = itemsAt(config.items, path) ?? [];
  const setItems = (next: MenuItem[]) => onChange({ ...config, items: replaceAt(config.items, path, next) });
  const problem = menuProblem(config.items, profiles ?? undefined);

  const add = (type: MenuItem["type"]) => {
    const key = freeKey(items);
    const item: MenuItem =
      type === "action"
        ? { type, key, action: { id: newActionId(), label: "New action", targets: unavailableTargets() } }
        : type === "workspace"
          ? { type, key, label: "New workspace action", profileId: "", mode: "activate" }
          : { type, key, label: "New menu", items: [] };
    setItems([...items, item]);
    select(items.length);
  };
  const move = (index: number, by: number) => {
    const target = index + by;
    if (target < 0 || target >= items.length) return;
    const next = [...items];
    [next[index], next[target]] = [next[target], next[index]];
    setItems(next);
    select(target);
  };
  const duplicate = (index: number) => {
    const copy = { ...duplicateItem(items[index]), key: freeKey(items) };
    setItems([...items.slice(0, index + 1), copy, ...items.slice(index + 1)]);
    select(index + 1);
  };

  const select = (index: number | null) => {
    setSelected(index);
    setMoveTo("");
    setEditProblem(null);
  };

  const remove = (index: number) => {
    const item = items[index];
    if (item.type === "submenu" && config.triggers.some((trigger) => isBelow(trigger.path, [...path, item.key]))) {
      setEditProblem("Reassign the triggers that open this menu before deleting it.");
      return;
    }
    setItems(items.filter((_, i) => i !== index));
    select(null);
  };

  const remap = (oldPath: string[], newPath: string[]) => config.triggers.map((trigger) =>
    isBelow(trigger.path, oldPath) ? { ...trigger, path: [...newPath, ...trigger.path.slice(oldPath.length)] } : trigger,
  );

  const update = (index: number, item: MenuItem) => {
    const previous = items[index];
    const keyChanged = previous.key !== item.key;
    const duplicates = items.some((sibling, i) => i !== index && sibling.key === item.key);
    // A duplicate submenu key would make existing trigger paths ambiguous.
    if (keyChanged && duplicates && (item.type === "submenu" || items.some((sibling) => sibling.type === "submenu" && sibling.key === item.key))) {
      setEditProblem(`Two items in one menu use ${item.key}.`);
      return;
    }
    setEditProblem(null);
    const next = items.map((it, i) => i === index ? item : it);
    onChange({
      ...config,
      items: replaceAt(config.items, path, next),
      triggers: item.type === "submenu" && keyChanged
        ? remap([...path, previous.key], [...path, item.key])
        : config.triggers,
    });
  };

  const current = selected !== null ? items[selected] : undefined;
  const possibleMoves = destinations(config.items).filter((menu) => JSON.stringify(menu.path) !== JSON.stringify(path)
    && !(current?.type === "submenu" && isBelow(menu.path, [...path, current.key])));
  const moveCurrent = () => {
    if (!current || selected === null) return;
    const destination = possibleMoves.find((menu) => JSON.stringify(menu.path) === moveTo);
    if (!destination) return;
    const children = itemsAt(config.items, destination.path);
    if (!children) return;
    const nextKey = children.some(({ key }) => key === current.key) ? freeKey(children) : current.key;
    if (!nextKey) {
      setEditProblem("The destination has no free key. Change a key there before moving this item.");
      return;
    }
    const withoutCurrent = replaceAt(config.items, path, items.filter((_, index) => index !== selected));
    const remainingChildren = itemsAt(withoutCurrent, destination.path);
    if (!remainingChildren) return;
    onChange({
      ...config,
      items: replaceAt(withoutCurrent, destination.path, [...remainingChildren, { ...current, key: nextKey }]),
      triggers: current.type === "submenu"
        ? remap([...path, current.key], [...destination.path, nextKey])
        : config.triggers,
    });
    setPath(destination.path);
    select(remainingChildren.length);
  };

  const onPreviewKey = (event: KeyboardEvent) => {
    if (!preview || isModifierKey(event.key)) return;
    event.preventDefault();
    const next = step(config.items, preview.path, event.key);
    const message = {
      enter: "Opened a menu.",
      up: "Went up.",
      cancel: "Cancelled.",
      help: "Options shown.",
      unknown: `Nothing on ${event.key}.`,
      run: next.kind === "run" ? `Would run ${next.label}. Preview never runs actions.` : "",
    }[next.kind];
    const nextPath = next.kind === "enter" || next.kind === "up" ? next.path : next.kind === "cancel" ? [] : preview.path;
    setPreview({ path: nextPath, message });
  };

  return (
    <section className="menu-editor" aria-label="Leader menu">
      <nav aria-label="Breadcrumbs" className="menu-row">
        <button type="button" onClick={() => { setPath([]); select(null); }}>
          Root
        </button>
        {breadcrumbs(config.items, path).map((label, i) => (
          <button key={path[i]} type="button" onClick={() => { setPath(path.slice(0, i + 1)); select(null); }}>
            › {label}
          </button>
        ))}
      </nav>
      <ul aria-label="Items" className="menu-items">
        {items.map((item, index) => (
          <li key={`${item.key}-${index}`} className="menu-row">
            <kbd>{item.key || "?"}</kbd>
            <button type="button" aria-pressed={selected === index} onClick={() => select(index)}>
              {itemLabel(item)}
            </button>
            {item.type === "submenu" && (
              <button type="button" onClick={() => { setPath([...path, item.key]); select(null); }}>
                Open
              </button>
            )}
            <button type="button" aria-label={`Move ${item.key} up`} disabled={index === 0} onClick={() => move(index, -1)}>↑</button>
            <button type="button" aria-label={`Move ${item.key} down`} disabled={index === items.length - 1} onClick={() => move(index, 1)}>↓</button>
            <button type="button" onClick={() => duplicate(index)}>Duplicate</button>
            <button type="button" onClick={() => remove(index)}>Delete</button>
          </li>
        ))}
      </ul>
      <div className="menu-row">
        <button type="button" onClick={() => add("action")}>Add action</button>
        <button type="button" onClick={() => add("workspace")}>Add workspace action</button>
        <button type="button" onClick={() => add("submenu")}>Add menu</button>
      </div>
      {current && selected !== null && (
        <div className="menu-item-form">
          <label className="item-field">
            Key
            <input
              className="key"
              value={current.key}
              maxLength={1}
              onKeyDown={(e) => {
                if (e.key.length === 1) {
                  e.preventDefault();
                  update(selected, { ...current, key: e.key });
                }
              }}
              onChange={(e) => update(selected, { ...current, key: e.target.value })}
            />
          </label>
          <label className="item-field">
            Label
            <input
              value={current.type === "action" ? current.action.label : current.label}
              onChange={(e) =>
                update(
                  selected,
                  current.type === "action"
                    ? { ...current, action: { ...current.action, label: e.target.value } }
                    : { ...current, label: e.target.value },
                )
              }
            />
          </label>
          {possibleMoves.length > 0 && (
            <div className="menu-row">
              <label>
                Move to
                <select value={moveTo} onChange={(event) => setMoveTo(event.target.value)}>
                  <option value="">Choose a menu</option>
                  {possibleMoves.map((menu) => (
                    <option key={JSON.stringify(menu.path)} value={JSON.stringify(menu.path)}>{menu.label}</option>
                  ))}
                </select>
              </label>
              <button type="button" disabled={!moveTo} onClick={moveCurrent}>Move</button>
            </div>
          )}
          {current.type === "action" && (
            <ActionEditor
              key={current.action.id}
              targets={current.action.targets}
              platform={platform}
              onPlatformChange={setPlatform}
              onChange={(targets) => update(selected, { ...current, action: { ...current.action, targets } })}
            />
          )}
          {current.type === "workspace" && (
            <WorkspaceEditor item={current} profiles={profiles} platform={hostPlatform} onChange={(item) => update(selected, item)} />
          )}
        </div>
      )}
      {(editProblem ?? problem) && <p className="field-problem" role="alert">{editProblem ?? problem}</p>}
      <div className="menu-row">
        <button type="button" onClick={() => setPreview(preview ? null : { path: [], message: "Press keys to try the menu." })}>
          {preview ? "Stop preview" : "Preview"}
        </button>
      </div>
      {preview && (
        <div className="overlay" tabIndex={0} role="group" aria-label="Preview" onKeyDown={onPreviewKey}>
          <span>{["Leader", ...breadcrumbs(config.items, preview.path)].join(" › ")}</span>
          <span role="status">{preview.message}</span>
        </div>
      )}
    </section>
  );
}
