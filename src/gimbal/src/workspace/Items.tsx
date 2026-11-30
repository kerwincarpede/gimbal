import { useId, useRef, useState, type KeyboardEvent, type PointerEvent } from "react";
import { Grip, Icon, type IconName } from "../app/icons";
import { useFlip } from "../app/motion";
import { hereName, useHost } from "../app/platform";
import { AppPicker, AppTile, TargetFields, TrustRow } from "../runtime/TargetFields";
import { PLATFORMS, PLATFORM_NAMES, type Action, type Target } from "../runtime/types";
import type { Health } from "./health";
import { moveItem, platformsOf, targetSummary } from "./profile";

const TYPE_ICONS: Record<Exclude<Target["type"], "unavailable" | "app">, IconName> = { folder: "folder", url: "url", command: "cmd" };

interface Props {
  items: Action[];
  health: (item: Action) => Health;
  onChange: (items: Action[], options?: { quiet?: boolean }) => void;
  onRemove: (item: Action) => void;
  onTrust?: () => void;
  empty?: string;
}

/** The things a workspace opens, in launch order, reordered by drag or the arrow keys. */
export default function Items({ items, health, onChange, onRemove, onTrust, empty }: Props) {
  const list = useRef<HTMLUListElement>(null);
  const [open, setOpen] = useState<Set<string>>(new Set());
  const [drag, setDrag] = useState<{ id: string; order: Action[] } | null>(null);
  const [announce, setAnnounce] = useState("");
  const shown = drag?.order ?? items;
  useFlip(list, shown.map((item) => item.id).join());

  const move = (from: number, to: number) => {
    if (to < 0 || to >= items.length) return;
    onChange(moveItem(items, from, to));
    setAnnounce(`${items[from].label} moved to position ${to + 1} of ${items.length}.`);
  };

  const startDrag = (event: PointerEvent<HTMLButtonElement>, id: string) => {
    if (event.button !== 0) return;
    event.currentTarget.setPointerCapture?.(event.pointerId);
    setDrag({ id, order: items });
  };
  const moveDrag = (event: PointerEvent<HTMLButtonElement>) => {
    if (!drag || !list.current) return;
    const rows = [...list.current.querySelectorAll<HTMLElement>(":scope > [data-k]")];
    const from = drag.order.findIndex((item) => item.id === drag.id);
    let to = rows.findIndex((row) => {
      const box = row.getBoundingClientRect();
      return event.clientY < box.top + box.height / 2;
    });
    if (to < 0) to = rows.length - 1;
    else if (to > from) to -= 1;
    if (to !== from) setDrag({ id: drag.id, order: moveItem(drag.order, from, to) });
  };
  const endDrag = () => {
    if (!drag) return;
    const changed = drag.order.some((item, index) => item.id !== items[index]?.id);
    if (changed) onChange(drag.order);
    setDrag(null);
  };

  const replace = (next: Action, quiet = true) => onChange(items.map((item) => (item.id === next.id ? next : item)), { quiet });

  return (
    <>
      <ul className="items" ref={list} aria-label="Things to open">
        {!shown.length && <li className="insp-empty">{empty ?? "Nothing here yet. Choose Add to pick an app, folder, website or command."}</li>}
        {shown.map((item, index) => (
          <ItemRow
            key={item.id}
            item={item}
            health={health(item)}
            open={open.has(item.id)}
            dragging={drag?.id === item.id}
            onToggle={() => setOpen((current) => {
              const next = new Set(current);
              if (!next.delete(item.id)) next.add(item.id);
              return next;
            })}
            onKey={(event) => {
              if (event.key === "ArrowUp" || event.key === "ArrowDown") {
                event.preventDefault();
                move(index, index + (event.key === "ArrowUp" ? -1 : 1));
              }
            }}
            onPointerDown={(event) => startDrag(event, item.id)}
            onPointerMove={moveDrag}
            onPointerUp={endDrag}
            onChange={replace}
            onRemove={() => onRemove(item)}
            onTrust={onTrust}
          />
        ))}
      </ul>
      <p className="visually-hidden" role="status">{announce}</p>
    </>
  );
}

interface RowProps {
  item: Action;
  health: Health;
  open: boolean;
  dragging: boolean;
  onToggle: () => void;
  onKey: (event: KeyboardEvent) => void;
  onPointerDown: (event: PointerEvent<HTMLButtonElement>) => void;
  onPointerMove: (event: PointerEvent<HTMLButtonElement>) => void;
  onPointerUp: () => void;
  onChange: (item: Action, quiet?: boolean) => void;
  onRemove: () => void;
  onTrust?: () => void;
}

function ItemRow({ item, health, open, dragging, onToggle, onKey, onPointerDown, onPointerMove, onPointerUp, onChange, onRemove, onTrust }: RowProps) {
  const { platform } = useHost();
  const ids = useId();
  const [choosing, setChoosing] = useState(false);
  const target = item.targets[platform];
  const summary = target.type === "unavailable" ? `Not set up on ${PLATFORM_NAMES[platform]}` : targetSummary(target);
  const others = PLATFORMS.filter((p) => p !== platform);
  const also = platformsOf(item).filter((p) => p !== platform);
  const healthIcon: IconName | null = health.kind === "ok" ? "check" : health.kind === "missing" ? "warn" : health.kind === "untrusted" ? "shield" : null;
  return (
    <li className={`item${dragging ? " dragging" : ""}`} data-k={item.id}>
      <div className="item-row">
        <button
          type="button"
          className="grip"
          aria-label={`Move ${item.label}. Use the arrow keys.`}
          onKeyDown={onKey}
          onPointerDown={onPointerDown}
          onPointerMove={onPointerMove}
          onPointerUp={onPointerUp}
          onPointerCancel={onPointerUp}
        >
          <Grip />
        </button>
        {target.type === "app" ? <AppTile name={item.label} /> : <span className="item-ic"><Icon name={target.type === "unavailable" ? "info" : TYPE_ICONS[target.type]} /></span>}
        <div className="item-txt">
          <b>{item.label}</b>
          <span>{summary}</span>
        </div>
        <span className={`hc ${health.kind === "ok" ? "ok" : health.kind === "off" ? "off" : "warn"}`}>
          {healthIcon && <Icon name={healthIcon} />}
          {health.kind === "off" ? "Skipped here" : health.text}
        </span>
        <button type="button" className="link-btn" aria-expanded={open} aria-label={`${open ? "Hide" : "Also on"} other computers for ${item.label}`} onClick={onToggle}>
          {open ? "Hide" : also.length ? `Also on ${also.map((p) => PLATFORM_NAMES[p]).join(", ")}` : "Also on…"}
        </button>
        <button type="button" className="icon-btn rm" aria-label={`Remove ${item.label}`} onClick={onRemove}>
          <Icon name="x" />
        </button>
      </div>
      {target.type === "command" && <TrustRow command={target.command} onTrusted={() => onTrust?.()} />}
      {health.kind === "missing" && target.type === "app" && !choosing && (
        <div className="fixrow">
          <Icon name="warn" />
          <p>{item.label} isn't installed on {hereName(platform)}. Gimbal skips it when you launch.</p>
          <button type="button" className="btn sm" onClick={() => setChoosing(true)}>Choose another app</button>
          <button type="button" className="btn sm ghost" onClick={onRemove}>Remove</button>
        </div>
      )}
      {choosing && (
        <div className="fixrow column">
          <AppPicker platform={platform} title="Choose another app" onClose={() => setChoosing(false)} onPick={(label, app) => {
            onChange({ ...item, label, targets: { ...item.targets, [platform]: { type: "app", app } } }, false);
            setChoosing(false);
          }} />
        </div>
      )}
      {health.kind === "off" && !open && (
        <div className="fixrow">
          <Icon name="info" />
          <p>Not set up on {PLATFORM_NAMES[platform]}, so it's skipped here.</p>
          <button type="button" className="btn sm" onClick={onToggle}>Set it up</button>
        </div>
      )}
      {open && (
        <div className="item-plat">
          <div className="field wide">
            <label htmlFor={`${ids}-name`}>Name</label>
            <input id={`${ids}-name`} type="text" value={item.label} autoComplete="off" onChange={(e) => onChange({ ...item, label: e.target.value })} />
          </div>
          {[platform, ...others].map((p) => (
            <div key={p} className="wide plat-block">
              <TargetFields
                target={item.targets[p]}
                platform={p}
                here={p === platform}
                onChange={(next) => onChange({ ...item, targets: { ...item.targets, [p]: next } })}
              />
            </div>
          ))}
        </div>
      )}
    </li>
  );
}
