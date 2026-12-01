import { useEffect, useLayoutEffect, useRef, useState, type CSSProperties, type PointerEvent as ReactPointerEvent } from "react";
import { createPortal } from "react-dom";
import { Icon } from "../app/icons";
import { keyLabel, keyName } from "../app/keys";
import { useHost } from "../app/platform";
import GimbalMark from "../app/GimbalMark";
import HyperMark from "../app/HyperMark";
import type { Platform } from "../runtime/types";
import { hyperKeySlotCode, hyperModifiersGlyph } from "./hyperOptions";
import { KINDS, KIND_ICONS, duplicateKeys, kindOf, labelOf, type Kind } from "./keymap";
import { clipboardCommand, typingAt } from "./clipboard";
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
  /** The key last copied or cut, which a free key can take. */
  clipboard?: MenuItem | null;
  /** Copies or cuts the item on `key` in this menu. */
  onCopy?: (key: string) => void;
  onCut?: (key: string) => void;
  /** Pastes the clipboard on `key`, replacing what is there, or on a free key the page picks when null. */
  onPaste?: (key: string | null) => void;
  /** Deletes the item on `key` in this menu. */
  onDelete?: (key: string) => void;
  /** Moves the item on `from` to `to`, swapping with whatever is there. */
  onMoveKey?: (from: string, to: string) => void;
}

/** How far the pointer moves before a press on a key becomes a drag. */
const DRAG_START = 6;

/** A key being dragged to another key. */
interface Dragging {
  from: string;
  label: string;
  cap: string;
  kind: Kind;
  over: string | null;
  x: number;
  y: number;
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

export default function KeyboardMap({ leader, leaders, path, selectedKey, adding, direction, onPath, onSelect, onOpen, onFree, onAdd, onLeader, hyper = false, hyperIncludeShift = true, onHyper, clipboard = null, onCopy, onCut, onPaste, onDelete, onMoveKey }: Props) {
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
  const [dragging, setDragging] = useState<Dragging | null>(null);
  // The right-click menu on a set key, where the pointer was.
  const [context, setContext] = useState<{ key: string; x: number; y: number } | null>(null);
  const contextMenu = useRef<HTMLDivElement>(null);
  // A drop ends with a click on the key it started on, which must not select it.
  const dropped = useRef(false);
  const selectedItem = selectedKey ? level.find((item) => item.key === selectedKey) : undefined;
  let index = 0;

  // The add menu floats over the page, below its key or above it when the
  // window has no room below, and always inside the window.
  useLayoutEffect(() => {
    const pop = popover.current;
    if (!pop || !adding) return;
    const place = () => {
      const anchor = wrap.current?.querySelector<HTMLElement>(`[data-key="${CSS.escape(adding)}"]`);
      if (!anchor) return;
      const box = anchor.getBoundingClientRect();
      const margin = 8;
      const below = box.bottom + 10;
      const above = box.top - 10 - pop.offsetHeight;
      const top = below + pop.offsetHeight <= window.innerHeight - margin || above < margin ? below : above;
      pop.style.left = `${Math.max(margin, Math.min(box.left, window.innerWidth - pop.offsetWidth - margin))}px`;
      pop.style.top = `${Math.max(margin, Math.min(top, window.innerHeight - pop.offsetHeight - margin))}px`;
    };
    place();
    window.addEventListener("resize", place);
    window.addEventListener("scroll", place, true);
    return () => {
      window.removeEventListener("resize", place);
      window.removeEventListener("scroll", place, true);
    };
  }, [adding]);
  useEffect(() => {
    popover.current?.querySelector<HTMLButtonElement>("button")?.focus();
  }, [adding]);

  // ⌘C, ⌘X and ⌘V (Ctrl elsewhere) copy, cut and paste keys, unless the user is typing or has text selected.
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      const command = clipboardCommand(event, platform === "macos");
      if (!command || event.defaultPrevented || typingAt(event.target) || window.getSelection()?.toString()) return;
      const key = selectedItem?.key;
      const run = command === "paste" ? (clipboard && onPaste ? () => onPaste(adding) : null) : key ? () => (command === "cut" ? onCut : onCopy)?.(key) : null;
      if (!run) return;
      event.preventDefault();
      run();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  // The right-click menu sits at the pointer, kept inside the window, and
  // closes on a click elsewhere or Escape, which returns focus to its key.
  useLayoutEffect(() => {
    const menu = contextMenu.current;
    if (!menu || !context) return;
    const margin = 8;
    menu.style.left = `${Math.max(margin, Math.min(context.x, window.innerWidth - menu.offsetWidth - margin))}px`;
    menu.style.top = `${Math.max(margin, Math.min(context.y, window.innerHeight - menu.offsetHeight - margin))}px`;
    menu.querySelector<HTMLButtonElement>("button:not(:disabled)")?.focus();
  }, [context]);
  useEffect(() => {
    if (!context) return;
    const away = (event: Event) => {
      if (!contextMenu.current?.contains(event.target instanceof Node ? event.target : null)) setContext(null);
    };
    const escape = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      event.stopPropagation();
      setContext(null);
      wrap.current?.querySelector<HTMLElement>(`[data-key="${CSS.escape(context.key)}"]`)?.focus();
    };
    document.addEventListener("pointerdown", away);
    document.addEventListener("keydown", escape, true);
    return () => {
      document.removeEventListener("pointerdown", away);
      document.removeEventListener("keydown", escape, true);
    };
  }, [context]);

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

  /**
   * Starts watching a press on a set key: once the pointer moves a few
   * pixels it drags the key, and letting go over another key moves it there.
   */
  const pressKey = (event: ReactPointerEvent<HTMLButtonElement>, ch: string, item: MenuItem, cap: string) => {
    if (!onMoveKey || !event.isPrimary || event.button !== 0) return;
    const start = { x: event.clientX, y: event.clientY, id: event.pointerId };
    let active = false;
    const keyAt = (x: number, y: number) => {
      const found = document.elementFromPoint?.(x, y)?.closest<HTMLElement>("[data-key]");
      return found && wrap.current?.contains(found) && found.dataset.key !== ch ? found.dataset.key ?? null : null;
    };
    const move = (next: PointerEvent) => {
      if (next.pointerId !== start.id) return;
      if (!active && Math.hypot(next.clientX - start.x, next.clientY - start.y) < DRAG_START) return;
      active = true;
      onFree(null);
      setDragging({ from: ch, label: labelOf(item), cap, kind: kindOf(item, platform), over: keyAt(next.clientX, next.clientY), x: next.clientX, y: next.clientY });
    };
    const finish = (next: PointerEvent, drop: boolean) => {
      if (next.pointerId !== start.id) return;
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      window.removeEventListener("pointercancel", cancel);
      window.removeEventListener("keydown", escape, true);
      if (!active) return;
      dropped.current = true;
      setTimeout(() => { dropped.current = false; }, 0);
      setDragging(null);
      const target = drop ? keyAt(next.clientX, next.clientY) : null;
      if (target) onMoveKey(ch, target);
    };
    const up = (next: PointerEvent) => finish(next, true);
    const cancel = (next: PointerEvent) => finish(next, false);
    const escape = (next: KeyboardEvent) => {
      if (next.key !== "Escape" || !active) return;
      next.stopPropagation();
      active = false;
      setDragging(null);
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      window.removeEventListener("pointercancel", cancel);
      window.removeEventListener("keydown", escape, true);
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
    window.addEventListener("pointercancel", cancel);
    window.addEventListener("keydown", escape, true);
  };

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
    const drag = dragging?.from === ch ? " lifted" : dragging?.over === ch ? (item ? " swap-to" : " drop-to") : "";
    return (
      <button
        key={slot?.code ?? `other-${ch}`}
        type="button"
        className={`kk ${item ? `typed ty-${kind}` : "free"}${only && kind !== only ? " dim" : ""}${selected ? " sel" : ""}${item && dup.has(ch) ? " dup" : ""}${markClass(found)}${sized(slot, cap)}${drag}`}
        style={{ "--i": i, ...(slot ? place(slot) : {}) } as CSSProperties}
        aria-label={`${hyperRoot ? "Hyper + " : ""}${slot?.name ?? keySpoken(ch, platform)}, ${name}${leaderWords(found)}`}
        aria-pressed={selected || undefined}
        title={item ? labelOf(item) : undefined}
        data-key={ch}
        onPointerDown={item ? (event) => pressKey(event, ch, item, cap) : undefined}
        onClick={() => {
          if (dropped.current) return;
          if (item) onSelect(ch);
          else onFree(adding === ch ? null : ch);
        }}
        onDoubleClick={() => item?.type === "submenu" && onOpen(ch)}
        onContextMenu={(event) => {
          // A set key offers copy and cut; a free key opens its add menu, which offers paste.
          if (!onCopy && !onPaste && !onDelete) return;
          event.preventDefault();
          // A right-click can still select a word in some webviews; clear it so ⌘C copies the key.
          window.getSelection()?.removeAllRanges();
          if (item) {
            onSelect(ch);
            onFree(null);
            setContext({ key: ch, x: event.clientX, y: event.clientY });
          } else {
            setContext(null);
            onFree(ch);
          }
        }}
      >
        <span className="kk-l">{cap}</span>
        {item && <span className="kk-n">{labelOf(item)}</span>}
        {item?.type === "submenu" && <span className="kk-sub">▸</span>}
        {leaderBadges(found)}
      </button>
    );
  };

  const modifier = platform === "macos" ? "⌘" : "Ctrl+";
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
          <div className="kbrow spec" role="group" aria-label="Leaders">
            <span className="kbside-h" aria-hidden="true">Leaders</span>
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
        {dragging && createPortal(
          <div className={`kk-ghost ty-${dragging.kind}`} style={{ left: dragging.x, top: dragging.y } as CSSProperties} aria-hidden="true">
            <span className="kk-l">{dragging.cap}</span>
            <span className="kk-n">{dragging.label}</span>
          </div>,
          document.body,
        )}
        {context && createPortal(
          <div className="kpop kctx" ref={contextMenu} role="menu" aria-label={`Key ${isNamedKey(context.key) ? keySpoken(context.key, platform) : context.key}`}>
            {level.find((item) => item.key === context.key)?.type === "submenu" && (
              <>
                <button type="button" role="menuitem" className="kt" onClick={() => { setContext(null); onOpen(context.key); }}>
                  <Icon name="menu" /><span>Open menu</span><span />
                </button>
                <hr className="kctx-sep" />
              </>
            )}
            <button type="button" role="menuitem" className="kt" disabled={!onCopy} onClick={() => { setContext(null); onCopy?.(context.key); }}>
              <Icon name="copy" /><span>Copy</span><kbd className="kc xs">{modifier}C</kbd>
            </button>
            <button type="button" role="menuitem" className="kt" disabled={!onCut} onClick={() => { setContext(null); onCut?.(context.key); }}>
              <Icon name="cut" /><span>Cut</span><kbd className="kc xs">{modifier}X</kbd>
            </button>
            <button type="button" role="menuitem" className="kt" disabled={!clipboard || !onPaste} title={clipboard ? `Replace this key with ${labelOf(clipboard)}` : "Copy a key first"} onClick={() => { setContext(null); onPaste?.(context.key); }}>
              <Icon name="paste" /><span>{clipboard ? <>Paste <b>{labelOf(clipboard)}</b></> : "Paste"}</span><span />
            </button>
            <hr className="kctx-sep" />
            <button type="button" role="menuitem" className="kt danger" disabled={!onDelete} onClick={() => { setContext(null); onDelete?.(context.key); }}>
              <Icon name="trash" /><span>Delete</span><span />
            </button>
          </div>,
          document.body,
        )}
        {adding && createPortal(
          <div className="kpop" ref={popover} role="menu" aria-label={`Add on ${isNamedKey(adding) ? keySpoken(adding, platform) : adding}`}>
            <div className="kp-h"><kbd className="kc sm">{keyText(adding, platform)}</kbd><span>What should <b>{keyText(adding, platform)}</b> do?</span></div>
            {clipboard && onPaste && (
              <button type="button" role="menuitem" className="kt" onClick={() => onPaste(adding)}>
                <span className={`tyb ty-${kindOf(clipboard, platform)}`}><Icon name={KIND_ICONS[kindOf(clipboard, platform)]} /></span>
                <span>Paste <b>{labelOf(clipboard)}</b></span>
              </button>
            )}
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
          </div>,
          document.body,
        )}
      </div>
      <p className="kbhint">
        {hyperRoot && <><b>Hold Hyper + key to run an action or open a menu.</b> </>}
        Click a key to edit it, or a dashed key to add one. Drag a key to move it, or right-click it to copy, paste or delete. A kind's tag shows only its keys. Double-click a menu to open it. Striped keys are kept for every menu, and a tagged key opens a leader.
        {path.length > 0 && <> <kbd className="kc xs">⌫</kbd> or a breadcrumb goes up.</>}
      </p>
    </>
  );
}
