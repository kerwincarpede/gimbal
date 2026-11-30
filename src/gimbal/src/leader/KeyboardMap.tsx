import { useEffect, useLayoutEffect, useRef, type CSSProperties } from "react";
import { Icon } from "../app/icons";
import { keyLabel } from "../app/keys";
import { useHost } from "../app/platform";
import GimbalMark from "../app/GimbalMark";
import { KB_ROWS, KINDS, KIND_ICONS, duplicateKeys, keyCap, kindOf, labelOf, type Kind } from "./keymap";
import { breadcrumbs, itemsAt } from "./navigation";
import { triggerPhrase } from "./triggers";
import type { Leader, MenuItem } from "./types";

interface Props {
  leader: Leader;
  leaders: Leader[];
  path: string[];
  /** The selected item's key at this level, or the free key being added. */
  selectedKey: string | null;
  adding: string | null;
  /** -1 going up, 1 going down, 0 staying: the map slides that way. */
  direction: number;
  onPath: (path: string[]) => void;
  onSelect: (key: string) => void;
  onOpen: (key: string) => void;
  onFree: (key: string | null) => void;
  onAdd: (key: string, kind: Kind) => void;
  onLeader: (leaderId: string) => void;
}

const RESERVED = [["esc", "Close"], ["⌫", "Back"], ["?", "Hints"]] as const;

/** The keyboard map for the current menu level, with the colour legend and breadcrumbs. */
export default function KeyboardMap({ leader, leaders, path, selectedKey, adding, direction, onPath, onSelect, onOpen, onFree, onAdd, onLeader }: Props) {
  const { platform } = useHost();
  const level = itemsAt(leader.items, path) ?? [];
  const dup = duplicateKeys(level);
  const crumbs = [leader.name, ...breadcrumbs(leader.items, path)];
  const all = KB_ROWS.join("");
  const others = level.filter((item) => !all.includes(item.key));
  const popover = useRef<HTMLDivElement>(null);
  let index = 0;

  const wrap = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const pop = popover.current;
    const anchor = adding ? wrap.current?.querySelector<HTMLElement>(`[data-key="${CSS.escape(adding)}"]`) : null;
    if (!pop || !anchor || !wrap.current) return;
    const outer = wrap.current.getBoundingClientRect();
    const box = anchor.getBoundingClientRect();
    pop.style.left = `${Math.max(0, Math.min(box.left - outer.left, outer.width - pop.offsetWidth))}px`;
    pop.style.top = `${box.bottom - outer.top + 10}px`;
  }, [adding]);
  useEffect(() => {
    popover.current?.querySelector<HTMLButtonElement>("button")?.focus();
  }, [adding]);

  const key = (ch: string, item: MenuItem | undefined) => {
    const i = index++;
    const kind = item ? kindOf(item, platform) : null;
    const name = item ? `${KINDS.find((k) => k.kind === kind)?.name}, ${labelOf(item)}` : "free";
    const selected = item ? selectedKey === ch : adding === ch;
    return (
      <button
        key={ch}
        type="button"
        className={`kk ${item ? `typed ty-${kind}` : "free"}${selected ? " sel" : ""}${item && dup.has(ch) ? " dup" : ""}`}
        style={{ "--i": i } as CSSProperties}
        aria-label={`${keyCap(ch)}, ${name}`}
        aria-pressed={selected || undefined}
        title={item ? labelOf(item) : undefined}
        data-key={ch}
        onClick={() => (item ? onSelect(ch) : onFree(adding === ch ? null : ch))}
        onDoubleClick={() => item?.type === "submenu" && onOpen(ch)}
      >
        <span className="kk-l">{keyCap(ch)}</span>
        {item && <span className="kk-n">{labelOf(item)}</span>}
        {item?.type === "submenu" && <span className="kk-sub">▸</span>}
      </button>
    );
  };

  return (
    <>
      <div className="map-head">
        <div className="map-title">
          <h2>Keyboard map</h2>
          <nav className="crumbs" aria-label="Menu path">
            {crumbs.map((crumb, i) => (
              <span key={i} className="crumb-wrap">
                {i > 0 && <span className="sep">›</span>}
                <button type="button" className="crumb" aria-current={i === crumbs.length - 1 ? "location" : undefined} onClick={() => onPath(path.slice(0, i))}>
                  {i === 0 && <GimbalMark size={13} />}
                  {crumb}
                </button>
              </span>
            ))}
          </nav>
        </div>
        <div className="legend" aria-label="Colours">
          {KINDS.map(({ kind, name }) => <span key={kind} className={`ty-${kind}`}><i />{name}</span>)}
        </div>
      </div>
      <div className="kbwrap" ref={wrap}>
        <div key={path.join(" ")} className={`kbmap${direction ? " enter" : ""}`} lang="en" style={{ "--from": `${direction * 14}px` } as CSSProperties} role="group" aria-label="Keys in this menu">
          {KB_ROWS.map((row, r) => (
            <div key={row} className="kbrow" data-o={r}>
              {[...row].map((ch) => key(ch, level.find((item) => item.key === ch)))}
            </div>
          ))}
          {others.length > 0 && (
            <div className="kbrow other">
              <span>Other keys</span>
              {others.map((item) => key(item.key, item))}
            </div>
          )}
          <div className="kbrow spec">
            {RESERVED.map(([cap, name]) => (
              <span key={cap} className="kk rsv wide" title={`${name}: kept in every menu`}>
                <span className="kk-l">{cap}</span>
                <span className="kk-n">{name}</span>
              </span>
            ))}
            {leaders.map((other) => {
              const me = other.id === leader.id;
              return (
                <button key={other.id} type="button" className={`kk wide ${me ? "lead" : "olead"}`} title={`${other.name} leader · ${triggerPhrase(other.trigger, platform)}`} aria-label={`${other.name} leader, ${triggerPhrase(other.trigger, platform)}${me ? ", this leader" : ""}`} onClick={() => onLeader(other.id)}>
                  <span className="kk-l">{other.trigger.key ? keyLabel(other.trigger.key, platform) : "—"}</span>
                  <span className="kk-n">{me ? "This leader" : other.name}</span>
                </button>
              );
            })}
          </div>
        </div>
        {adding && (
          <div className="kpop" ref={popover} role="menu" aria-label={`Add on ${adding}`} onKeyDown={(e) => {
            if (e.key === "Escape") {
              e.stopPropagation();
              onFree(null);
            }
          }}>
            <div className="kp-h"><kbd className="kc sm">{adding}</kbd><span>What should <b>{adding}</b> do?</span></div>
            {KINDS.map(({ kind, does }) => (
              <button key={kind} type="button" role="menuitem" className="kt" onClick={() => onAdd(adding, kind)}>
                <span className={`tyb ty-${kind}`}><Icon name={KIND_ICONS[kind]} /></span>
                <span>{does}</span>
              </button>
            ))}
            <button type="button" role="menuitem" className="kt" onClick={() => onFree(null)}>
              <span />
              <span className="faint">Cancel</span>
            </button>
          </div>
        )}
      </div>
      <p className="kbhint">
        Click a key to edit it, or a dashed key to add one. Double-click a menu to open it.
        {path.length > 0 && <> <kbd className="kc xs">⌫</kbd> or a breadcrumb goes up.</>}
      </p>
    </>
  );
}
