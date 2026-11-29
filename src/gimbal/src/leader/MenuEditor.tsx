import { useState, type KeyboardEvent } from "react";
import TargetEditor from "../runtime/TargetEditor";
import { unavailableTargets, type Platform } from "../runtime/types";
import { breadcrumbs, isModifierKey, itemsAt, menuProblem, step } from "./navigation";
import { freeKey, newActionId, replaceAt } from "./tree";
import type { LeaderConfig, MenuItem } from "./types";

interface Props {
  config: LeaderConfig;
  onChange: (config: LeaderConfig) => void;
}

/** Builds and edits the leader menu tree without any JSON. */
export default function MenuEditor({ config, onChange }: Props) {
  const [path, setPath] = useState<string[]>([]);
  const [selected, setSelected] = useState<number | null>(null);
  const [preview, setPreview] = useState<{ path: string[]; message: string } | null>(null);
  // The platform tab stays where the user left it when another action is picked.
  const [platform, setPlatform] = useState<Platform>("macos");
  const items = itemsAt(config.items, path) ?? [];
  const setItems = (next: MenuItem[]) => onChange({ ...config, items: replaceAt(config.items, path, next) });
  const problem = menuProblem(config.items);

  const add = (type: MenuItem["type"]) => {
    const key = freeKey(items);
    const item: MenuItem =
      type === "action"
        ? { type, key, action: { id: newActionId(), label: "New action", targets: unavailableTargets() } }
        : { type, key, label: "New menu", items: [] };
    setItems([...items, item]);
    setSelected(items.length);
  };
  const move = (index: number, by: number) => {
    const target = index + by;
    if (target < 0 || target >= items.length) return;
    const next = [...items];
    [next[index], next[target]] = [next[target], next[index]];
    setItems(next);
    setSelected(target);
  };
  const duplicate = (index: number) => {
    const copy = structuredClone(items[index]);
    copy.key = freeKey(items);
    if (copy.type === "action") copy.action.id = newActionId();
    setItems([...items.slice(0, index + 1), copy, ...items.slice(index + 1)]);
  };
  const remove = (index: number) => {
    setItems(items.filter((_, i) => i !== index));
    setSelected(null);
  };
  const update = (index: number, item: MenuItem) => setItems(items.map((it, i) => (i === index ? item : it)));
  const current = selected !== null ? items[selected] : undefined;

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
        <button type="button" onClick={() => { setPath([]); setSelected(null); }}>
          Root
        </button>
        {breadcrumbs(config.items, path).map((label, i) => (
          <button key={path[i]} type="button" onClick={() => { setPath(path.slice(0, i + 1)); setSelected(null); }}>
            › {label}
          </button>
        ))}
      </nav>
      <ul aria-label="Items" className="menu-items">
        {items.map((item, index) => (
          <li key={`${item.key}-${index}`} className="menu-row">
            <kbd>{item.key || "?"}</kbd>
            <button type="button" aria-pressed={selected === index} onClick={() => setSelected(index)}>
              {item.type === "submenu" ? `${item.label} …` : item.action.label}
            </button>
            {item.type === "submenu" && (
              <button type="button" onClick={() => { setPath([...path, item.key]); setSelected(null); }}>
                Open
              </button>
            )}
            <button type="button" aria-label={`Move ${item.key} up`} onClick={() => move(index, -1)}>↑</button>
            <button type="button" aria-label={`Move ${item.key} down`} onClick={() => move(index, 1)}>↓</button>
            <button type="button" onClick={() => duplicate(index)}>Duplicate</button>
            <button type="button" onClick={() => remove(index)}>Delete</button>
          </li>
        ))}
      </ul>
      <div className="menu-row">
        <button type="button" onClick={() => add("action")}>Add action</button>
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
              value={current.type === "submenu" ? current.label : current.action.label}
              onChange={(e) =>
                update(
                  selected,
                  current.type === "submenu"
                    ? { ...current, label: e.target.value }
                    : { ...current, action: { ...current.action, label: e.target.value } },
                )
              }
            />
          </label>
          {current.type === "action" && (
            <TargetEditor
              key={current.action.id}
              value={current.action.targets}
              platform={platform}
              onPlatformChange={setPlatform}
              onChange={(targets) => update(selected, { ...current, action: { ...current.action, targets } })}
            />
          )}
        </div>
      )}
      {problem && <p className="field-problem" role="alert">{problem}</p>}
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
