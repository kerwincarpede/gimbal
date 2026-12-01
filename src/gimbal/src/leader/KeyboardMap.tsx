import { useEffect, useLayoutEffect, useRef, useState, type CSSProperties } from "react";
import { Icon } from "../app/icons";
import { keyLabel, keyName } from "../app/keys";
import { useHost } from "../app/platform";
import GimbalMark from "../app/GimbalMark";
import HyperMark from "../app/HyperMark";
import type { Platform } from "../runtime/types";
import { hyperKeySlotCode, hyperModifiersGlyph } from "./hyperOptions";
import { KINDS, KIND_ICONS, duplicateKeys, kindOf, labelOf, type Kind } from "./keymap";
import KeyboardPicker from "./KeyboardPicker";
import { keyboardBoard, triggerCode, type Slot } from "./layout";
import { isNamedKey, keyCap, keySpoken, keyText } from "./menuKeys";
import { breadcrumbs, itemsAt } from "./navigation";
import { triggerPhrase } from "./triggers";
import type { HyperKey, Leader, MenuItem } from "./types";
import { useKeyboard } from "./useKeyboard";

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
  /** Hyper key is on for this computer: `true` highlights Caps Lock, or a specific `HyperKey` highlights that key. */
  hyper?: boolean | HyperKey;
  /** Whether Shift is included in the Hyper modifier chord. */
  hyperIncludeShift?: boolean;
  /** Open the Hyper assignments from its physical key on the map. */
  onHyper?: () => void;
}

/** A leader whose trigger ends on a key of the map. */
interface Mark {
  leader: Leader;
  me: boolean;
  text: string;
}

/** The modifiers of a shortcut trigger as this platform writes them, such as `⌃⌥` or `Ctrl+Alt`. */
function chordModifiers(trigger: Leader["trigger"], platform: Platform): string {
  if (trigger.mode !== "shortcut" || !trigger.key.includes("+")) return "";
  const main = trigger.key.split("+").pop() ?? "";
  const label = keyLabel(trigger.key, platform);
  const name = keyName(main, platform);
  return (label.endsWith(name) ? label.slice(0, -name.length) : "").replace(/\+$/, "");
}

/** A legend too long for a narrow keycap, such as the numpad's `Enter` or `clear`, is set smaller to fit inside it. */
function tight(cap: string, width = 1): string {
  return width <= 1.5 && [...cap].length > 4 ? " tight" : "";
}

/** A slot's size classes: wide keys, and short ones such as a laptop's function row and arrows, which show only their legend. */
function sized(slot: Slot | undefined, cap: string): string {
  if (!slot) return tight(cap);
  return `${slot.w > 1.5 ? " wide" : ""}${slot.h < 1 ? " short" : ""}${tight(cap, slot.w)}`;
}

/** The keyboard map for the current menu level, with its menu path as crumbs, a filter tag for each kind and a keyboard picker. */

export default function KeyboardMap({ leader, leaders, path, selectedKey, adding, direction, onPath, onSelect, onOpen, onFree, onAdd, onLeader, hyper = false, hyperIncludeShift = true, onHyper }: Props) {
  const { platform } = useHost();
  const level = itemsAt(leader.items, path) ?? [];
  const hyperRoot = leader.trigger.mode === "hyper" && !path.length;
  const dup = duplicateKeys(level);
  const crumbs = [leader.name, ...breadcrumbs(leader.items, path)];
  const [keyboard, setKeyboard] = useKeyboard(platform);
  const board = keyboardBoard(platform, keyboard);
  const slots = board.slots;
  const onMap = new Set(slots.map((slot) => slot.key).filter(Boolean));
  const others = level.filter((item) => !onMap.has(item.key));
  const marks = new Map<string, Mark[]>();
  for (const other of leaders) {
    if (!other.trigger.key || other.trigger.mode === "hyper") continue;
    const code = triggerCode(other.trigger.key);
    const me = other.id === leader.id;
    const mods = chordModifiers(other.trigger, platform);
    const text = `${mods ? `${mods} ` : ""}${me ? "Leader" : other.name}`;
    marks.set(code, [...(marks.get(code) ?? []), { leader: other, me, text }]);
  }
  // A kind tag picked above the map dims the keys that do something else.
  const [only, setOnly] = useState<Kind | null>(null);
  const popover = useRef<HTMLDivElement>(null);
  const wrap = useRef<HTMLDivElement>(null);
  let index = 0;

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

  // A click anywhere but the add menu or another free key, or Escape, closes
  // the add menu without adding anything. A free key's own click opens its menu.
  useEffect(() => {
    if (!adding) return;
    const away = (event: Event) => {
      const target = event.target instanceof Element ? event.target : null;
      if (popover.current?.contains(target) || target?.closest(".kk.free")) return;
      onFree(null);
    };
    const escape = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      event.stopPropagation();
      onFree(null);
      wrap.current?.querySelector<HTMLElement>(`[data-key="${CSS.escape(adding)}"]`)?.focus();
    };
    document.addEventListener("pointerdown", away);
    document.addEventListener("keydown", escape);
    return () => {
      document.removeEventListener("pointerdown", away);
      document.removeEventListener("keydown", escape);
    };
  }, [adding, onFree]);

  const leaderBadges = (found: Mark[] | undefined) =>
    found?.length ? (
      <span className="kk-lds" aria-hidden="true">
        {(found ?? []).map(({ leader: other, me, text }) => (
          <span key={other.id} className={`kk-ld${me ? " me" : ""}`}>{text}</span>
        ))}
      </span>
    ) : null;
  const leaderWords = (found: Mark[] | undefined) =>
    (found ?? []).map(({ leader: other, me }) => `, ${me ? "this leader's key" : `${other.name} leader's key`}: ${triggerPhrase(other.trigger, platform)}`).join("");
  const markClass = (found: Mark[] | undefined) => (found?.some((mark) => mark.me) ? " leadk" : found?.length ? " oleadk" : "");

  const place = (slot: Slot): CSSProperties => ({ "--x": slot.x, "--y": slot.y, "--w": slot.w, "--h": slot.h } as CSSProperties);

  const key = (ch: string, item: MenuItem | undefined, slot?: Slot) => {
    const i = index++;
    const kind = item ? kindOf(item, platform) : null;
    const name = item ? `${KINDS.find((k) => k.kind === kind)?.name}, ${labelOf(item)}` : "free";
    const selected = item ? selectedKey === ch : adding === ch;
    const found = slot ? marks.get(slot.code) : undefined;
    const cap = slot?.cap ?? keyCap(ch, platform);
    return (
      <button
        key={slot?.code ?? `other-${ch}`}
        type="button"
        className={`kk ${item ? `typed ty-${kind}` : "free"}${only && kind !== only ? " dim" : ""}${selected ? " sel" : ""}${item && dup.has(ch) ? " dup" : ""}${markClass(found)}${sized(slot, cap)}`}
        style={{ "--i": i, ...(slot ? place(slot) : {}) } as CSSProperties}
        aria-label={`${hyperRoot ? "Hyper + " : ""}${slot?.name ?? keySpoken(ch, platform)}, ${name}${leaderWords(found)}`}
        aria-pressed={selected || undefined}
        title={item ? labelOf(item) : undefined}
        data-key={ch}
        onClick={() => (item ? onSelect(ch) : onFree(adding === ch ? null : ch))}
        onDoubleClick={() => item?.type === "submenu" && onOpen(ch)}
      >
        <span className="kk-l">{cap}</span>
        {item && <span className="kk-n">{labelOf(item)}</span>}
        {item?.type === "submenu" && <span className="kk-sub">▸</span>}
        {leaderBadges(found)}
      </button>
    );
  };

  const hyperSlot = hyper === true ? "CapsLock" : hyper ? hyperKeySlotCode(hyper) : null;
  const hyperMods = hyperModifiersGlyph(hyperIncludeShift);

  /** A key menus cannot use: kept for the overlay, or not a menu key at all. */
  const fixed = (slot: Slot) => {
    const found = marks.get(slot.code);
    const why = slot.reserved ? `kept in every menu: ${slot.reserved}` : "not used in menus";
    // A leader's own key, or the configured Hyper key, is not faded like other keys menus can't use.
    const isHyper = hyperSlot !== null && slot.code === hyperSlot;
    const trigger = !slot.reserved && (!!found?.length || isHyper);
    const cap = trigger && slot.code === "CapsLock" ? keyName(slot.code, platform) : slot.cap;
    // The Hyper key opens the Hyper leader, so it is outlined like any leader's own key while that leader is shown.
    const hyperLead = isHyper && leader.trigger.mode === "hyper";
    return (
      <button
        key={slot.code}
        type="button"
        disabled={!isHyper || !onHyper}
        onClick={isHyper ? onHyper : undefined}
        className={`kk ${slot.reserved ? "rsv" : trigger ? "trig" : "na"}${isHyper ? " hyper-trigger" : ""}${hyperLead ? " leadk" : markClass(found)}${sized(slot, cap)}`}
        style={place(slot)}
        aria-label={`${slot.name}, ${why}${isHyper ? `, Hyper: hold it with a key for ${hyperMods}` : ""}${hyperLead ? ", this leader's key" : ""}${leaderWords(found)}`}
        title={isHyper ? `Hyper: hold it with another key for ${hyperMods}. Click to assign shortcuts.` : slot.reserved ? `${slot.reserved}: kept in every menu` : "Menus can't use this key"}
      >
        <span className="kk-l">{cap}</span>
        {slot.reserved && <span className="kk-n">{slot.reserved}</span>}
        {isHyper && <span className="kk-n hyper-label" aria-hidden="true"><HyperMark size={12} /><span>Hyper</span></span>}
        {leaderBadges(found)}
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
                  {i === 0 && (leader.trigger.mode === "hyper" ? <HyperMark size={14} /> : <GimbalMark size={12} />)}
                  {crumb}
                </button>
              </span>
            ))}
          </nav>
        </div>
        <div className="map-tools">
          <div className="kind-tags" role="group" aria-label="Show only">
            {KINDS.map(({ kind, name }) => (
              <button key={kind} type="button" className={`kind-tag ty-${kind}`} aria-pressed={only === kind} onClick={() => setOnly(only === kind ? null : kind)}>
                {name}
              </button>
            ))}
          </div>
          <KeyboardPicker platform={platform} keyboard={keyboard} onChange={setKeyboard} />
        </div>
      </div>
      <div className="kbwrap" ref={wrap}>
        <div key={path.join(" ")} className={`kbmap${direction ? " enter" : ""}${path.length ? " inmenu" : ""}`} lang="en" style={{ "--cols": board.width, "--rows": board.height, "--from": `${direction * 14}px` } as CSSProperties} role="group" aria-label="Keys in this menu">
          <div className="kbfull">
            {slots.map((slot) => (slot.key ? key(slot.key, level.find((item) => item.key === slot.key), slot) : fixed(slot)))}
          </div>
          {others.length > 0 && (
            <div className="kbrow other">
              <span>Other keys</span>
              {others.map((item) => key(item.key, item))}
            </div>
          )}
          <div className="kbrow spec" aria-label="Leaders">
            {leaders.map((other) => {
              const me = other.id === leader.id;
              return (
                <button key={other.id} type="button" className={`kk wide ${me ? "lead" : "olead"}${other.trigger.mode === "hyper" ? " hyper-leader" : ""}`} title={`${other.name} leader · ${triggerPhrase(other.trigger, platform)}`} aria-label={`${other.name} leader, ${triggerPhrase(other.trigger, platform)}${me ? ", this leader" : ""}`} onClick={() => onLeader(other.id)}>
                  <span className="kk-l">{other.trigger.mode === "hyper" && <HyperMark size={16} />}{other.trigger.key ? keyLabel(other.trigger.key, platform) : "—"}</span>
                  <span className="kk-n">{me ? "This leader" : other.name}</span>
                </button>
              );
            })}
          </div>
        </div>
        {adding && (
          <div className="kpop" ref={popover} role="menu" aria-label={`Add on ${isNamedKey(adding) ? keySpoken(adding, platform) : adding}`}>
            <div className="kp-h"><kbd className="kc sm">{keyText(adding, platform)}</kbd><span>What should <b>{keyText(adding, platform)}</b> do?</span></div>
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
        {hyperRoot && <><b>Hold Hyper + key to run an action or open a menu.</b> </>}
        Click a key to edit it, or a dashed key to add one. A kind's tag shows only its keys. Double-click a menu to open it. Striped keys are kept for every menu, and a tagged key opens a leader.
        {path.length > 0 && <> <kbd className="kc xs">⌫</kbd> or a breadcrumb goes up.</>}
      </p>
    </>
  );
}
