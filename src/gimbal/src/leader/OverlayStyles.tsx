import type { CSSProperties } from "react";
import { Icon } from "../app/icons";
import type { Platform } from "../runtime/types";
import { KIND_ICONS, kindOf, labelOf } from "./keymap";
import { GRID_GHOSTS, GRID_PITCH, gridRows, gridSpots, ringSpot } from "./menuLayout";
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
  return text ? <p role="status" className="ov-fb">{text}</p> : null;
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
  return (
    <>
      <div className="ov-head">
        <Led />
        <Crumbs crumbs={view.crumbs} />
        {view.trigger && <span className="ov-trig">{view.trigger}</span>}
        <kbd className="kc xs">esc</kbd>
      </div>
      <Feedback text={view.feedback} />
      <Wait view={view} />
      <div className="ov-garea" style={{ height: gridRows(spots) * GRID_PITCH - (GRID_PITCH - 50) }}>
        {GRID_GHOSTS.map((ghost) => (
          <span key={ghost.key} className="ov-ghost" style={at(ghost.column, ghost.row)} aria-hidden="true">{ghost.key.toUpperCase()}</span>
        ))}
        {view.showing && (
          <ul className="ov-grid" aria-label="Options">
            {view.items.map((item, index) => {
              const { kind, cap, label, fire } = itemParts(item, view);
              const spot = spots[index];
              return (
                <li key={`${item.key}-${index}`} className={`ty-${kind}`} style={{ ...at(spot.column, spot.row), "--i": spot.wave } as CSSProperties}>
                  <button type="button" tabIndex={-1} className={fire ? "ov-gk fire" : "ov-gk"} aria-label={`${cap}, ${label}`} onClick={() => view.press(item.key)}>
                    <b>{cap}</b>
                    {item.type === "submenu" && <i>▸</i>}
                    <span>{label}</span>
                  </button>
                </li>
              );
            })}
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
        <ul className="ov-ring" aria-label="Options">
          {view.items.map((item, index) => {
            const { kind, cap, label, fire } = itemParts(item, view);
            const { x, y } = ringSpot(index, count);
            return (
              <li
                key={`${item.key}-${index}`}
                className={`ty-${kind}`}
                style={{ left: `calc(50% + ${x}px)`, top: `calc(50% + ${y}px)`, "--i": index, "--ix": `${-x}px`, "--iy": `${-y}px` } as CSSProperties}
              >
                <button type="button" tabIndex={-1} className={fire ? "ov-rk fire" : "ov-rk"} aria-label={`${cap}, ${label}`} onClick={() => view.press(item.key)}>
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
