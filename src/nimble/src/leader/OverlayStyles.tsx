import type { CSSProperties } from "react";
import { Icon } from "../app/icons";
import type { Platform } from "../runtime/types";
import { KIND_ICONS, kindOf, labelOf } from "./keymap";
import { GRID_GHOSTS, GRID_PITCH, gridSpots, ringLayout } from "./menuLayout";
import { keyText } from "./menuKeys";
import type { MenuStyle } from "./menuSettings";
import type { MenuItem } from "./types";

/** What every style shows of the open menu. */
export interface MenuView {
  items: MenuItem[];
  /** The leader's name, then each submenu on the path. */
  crumbs: string[];
  /** How the leader is pressed, such as `Tap Right ⌘`, or empty. */
  trigger: string;
  feedback: string | null;
  /** Whether the options show, as the leader's hint setting says. */
  showing: boolean;
  /** Whether this is a read-only report of a run that failed after closing. */
  reporting: boolean;
  /** The key whose item is about to run. */
  firing: string | null;
  platform: Platform;
  press: (key: string) => void;
}

/** The menu's body in the chosen style. */
export default function MenuBody({ style, view }: { style: MenuStyle; view: MenuView }) {
  // A failure reported after the menu closed gets the whole window, so a
  // long reason is never cut short. Glass list already shows it in full.
  if (view.reporting && style !== "glassList") return <Report view={view} />;
  switch (style) {
    case "keyGrid":
      return <KeyGrid view={view} />;
    case "dock":
      return <Dock view={view} />;
    case "ring":
      return <Ring view={view} />;
    default:
      return <GlassList view={view} />;
  }
}

function Led() {
  return <span className="ov-led" aria-hidden="true" />;
}

function Crumbs({ crumbs }: { crumbs: string[] }) {
  return (
    <nav aria-label="Menu path" className="ov-crumbs">
      {crumbs.map((crumb, i) => (
        <span key={i}>
          {i > 0 && <i> › </i>}
          {i === 0 ? <b className="ov-name">{crumb}</b> : <b>{crumb}</b>}
        </span>
      ))}
    </nav>
  );
}

function Feedback({ text }: { text: string | null }) {
  return text ? <p role="status" className="ov-fb" title={text}>{text}</p> : null;
}

/** The read-only report of a run that failed after the menu closed, in full. */
function Report({ view }: { view: MenuView }) {
  return (
    <div className="ov-report">
      <div className="ov-report-head">
        <Led />
        <Crumbs crumbs={view.crumbs} />
      </div>
      <p role="status" className="ov-fb">{view.feedback}</p>
      <small><kbd className="kc xs">esc</kbd> close</small>
    </div>
  );
}

function Wait({ view }: { view: MenuView }) {
  if (view.showing || view.reporting) return null;
  return <p className="ov-wait">Press a key, or <kbd className="kc xs">?</kbd> for options.</p>;
}

/** The keycap, label and type colour each style gives an item. */
function itemParts(item: MenuItem, view: MenuView) {
  const kind = kindOf(item, view.platform);
  return { kind, cap: keyText(item.key, view.platform), label: labelOf(item), fire: view.firing === item.key };
}

/** A panel listing a row for each key, with its label and type. */
function GlassList({ view }: { view: MenuView }) {
  return (
    <>
      <div className="ov-head">
        <Led />
        <Crumbs crumbs={view.crumbs} />
        {view.trigger && <span className="ov-trig">{view.trigger}</span>}
      </div>
      <Feedback text={view.feedback} />
      {view.showing && (
        <ul className="ov-list" aria-label="Options">
          {view.items.map((item, index) => {
            const { kind, cap, label, fire } = itemParts(item, view);
            return (
              <li key={`${item.key}-${index}`} style={{ "--i": index } as CSSProperties}>
                <button type="button" tabIndex={-1} className={fire ? "fire" : undefined} onClick={() => view.press(item.key)}>
                  <kbd className="kc sm">{cap}</kbd>
                  <span>{label}</span>
                  <span className={`ov-type ty-${kind}`}>
                    <Icon name={KIND_ICONS[kind]} />
                    {item.type === "submenu" && "▸"}
                  </span>
                </button>
              </li>
            );
          })}
          {!view.items.length && <li className="ov-wait">Nothing in this menu yet.</li>}
        </ul>
      )}
      <Wait view={view} />
      <div className="ov-foot">
        <span><kbd className="kc xs">?</kbd> options</span>
        <span><kbd className="kc xs">⌫</kbd> back</span>
        <span><kbd className="kc xs">esc</kbd> close</span>
      </div>
    </>
  );
}

/** Keycaps at their places on the keyboard, rippling in from the middle. */
function KeyGrid({ view }: { view: MenuView }) {
  const spots = gridSpots(view.items.map((item) => item.key));
  const at = (column: number, row: number) => ({ left: column * GRID_PITCH, top: row * GRID_PITCH });
  const key = (item: MenuItem, index: number, style?: CSSProperties) => {
    const { kind, cap, label, fire } = itemParts(item, view);
    return (
      <li key={`${item.key}-${index}`} className={`ty-${kind}`} style={{ ...style, "--i": spots[index].wave } as CSSProperties}>
        <button type="button" tabIndex={-1} className={fire ? "ov-gk fire" : "ov-gk"} aria-label={`${cap}, ${label}`} title={label} onClick={() => view.press(item.key)}>
          <b>{cap}</b>
          {item.type === "submenu" && <i>▸</i>}
          <span>{label}</span>
        </button>
      </li>
    );
  };
  const placed = view.items.map((item, index) => ({ item, index })).filter(({ index }) => !spots[index].extra);
  const spare = view.items.map((item, index) => ({ item, index })).filter(({ index }) => spots[index].extra);
  return (
    <>
      <div className="ov-head">
        <Led />
        <Crumbs crumbs={view.crumbs} />
        {/* Feedback shares the header line, so it never pushes the keys down. */}
        {view.feedback ? <Feedback text={view.feedback} /> : view.trigger && <span className="ov-trig">{view.trigger}</span>}
        <kbd className="kc xs">esc</kbd>
      </div>
      <div className="ov-garea">
        {GRID_GHOSTS.map((ghost) => (
          <span key={ghost.key} className="ov-ghost" style={at(ghost.column, ghost.row)} aria-hidden="true">{ghost.key.toUpperCase()}</span>
        ))}
        {view.showing && (
          <ul className="ov-grid" aria-label="Options">
            {placed.map(({ item, index }) => key(item, index, at(spots[index].column, spots[index].row)))}
          </ul>
        )}
      </div>
      <div className="ov-gmore">
        <Wait view={view} />
        {view.showing && !view.items.length && <p className="ov-wait">Nothing in this menu yet.</p>}
        {view.showing && spare.length > 0 && (
          <ul className="ov-gextra" aria-label="More options">
            {spare.map(({ item, index }) => key(item, index))}
          </ul>
        )}
      </div>
    </>
  );
}

/** A strip of labelled keycaps that rises and cascades in. */
function Dock({ view }: { view: MenuView }) {
  return (
    <>
      <div className="ov-dcrumb">
        <Led />
        <Crumbs crumbs={view.crumbs} />
      </div>
      {view.showing ? (
        <ul className="ov-dock" aria-label="Options">
          {view.items.map((item, index) => {
            const { kind, cap, label, fire } = itemParts(item, view);
            return (
              <li key={`${item.key}-${index}`} className={`ty-${kind}`} style={{ "--i": index } as CSSProperties}>
                <button type="button" tabIndex={-1} className={fire ? "ov-dk fire" : "ov-dk"} aria-label={`${cap}, ${label}`} onClick={() => view.press(item.key)}>
                  <kbd className="kc">{cap}</kbd>
                  <span>{label}{item.type === "submenu" && " ▸"}</span>
                </button>
              </li>
            );
          })}
          {!view.items.length && <li className="ov-wait">Nothing in this menu yet.</li>}
        </ul>
      ) : (
        <Wait view={view} />
      )}
      <div className="ov-desc">{view.feedback ? <Feedback text={view.feedback} /> : <kbd className="kc xs">esc</kbd>}</div>
    </>
  );
}

/** Keys around a hub, spinning open from the centre. */
function Ring({ view }: { view: MenuView }) {
  const count = view.items.length;
  const { tier, spots } = ringLayout(count);
  return (
    <>
      <div className="ov-hub">
        <Led />
        <Crumbs crumbs={view.crumbs} />
        <Feedback text={view.feedback} />
        {!view.feedback && !view.reporting && (
          <small>{!view.showing ? <>Press a key, or <kbd className="kc xs">?</kbd></> : !count ? "Nothing in this menu yet." : view.crumbs.length > 1 ? "⌫ back" : "esc to close"}</small>
        )}
      </div>
      {view.showing && (
        <ul className={`ov-ring t-${tier}`} aria-label="Options">
          {view.items.map((item, index) => {
            const { kind, cap, label, fire } = itemParts(item, view);
            const { x, y } = spots[index];
            return (
              <li
                key={`${item.key}-${index}`}
                className={`ty-${kind}`}
                style={{ left: `calc(50% + ${x}px)`, top: `calc(50% + ${y}px)`, "--i": index, "--ix": `${-x}px`, "--iy": `${-y}px` } as CSSProperties}
              >
                <button type="button" tabIndex={-1} className={fire ? "ov-rk fire" : "ov-rk"} aria-label={`${cap}, ${label}`} title={label} onClick={() => view.press(item.key)}>
                  <kbd className="kc">{cap}</kbd>
                  <span>{label}{item.type === "submenu" && " ▸"}</span>
                </button>
              </li>
            );
          })}
        </ul>
      )}
    </>
  );
}
