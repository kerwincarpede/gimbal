import { useId, useState } from "react";
import { Icon } from "../app/icons";
import { useOpenAppRules } from "../app/openAppRules";
import { useHost } from "../app/platform";
import { AppTile, CommandFields } from "../runtime/TargetFields";
import type { Platform } from "../runtime/types";
import type { Displays, Placement, Profile, RelativeRect, SavedLayout } from "./api";
import {
  LAYOUT_PRESETS,
  ambiguousPlacements,
  appItemsForPlatform,
  canvasDisplays,
  connectedSetup,
  layoutTopologyLabel,
  presetOf,
  sameTopology,
  updateRectField,
} from "./layouts";
import { PlacementDestination, WorkspacePicker } from "./Destinations";
import { plural } from "./profile";
import { EXCLUDED_LABEL, isExcludedItem, useExcludedApps, type ExcludedApps } from "./rules";

function joinNames(names: string[]): string {
  if (names.length <= 1) return names[0] ?? "";
  if (names.length === 2) return `${names[0]} and ${names[1]}`;
  return `${names.slice(0, -1).join(", ")} and ${names[names.length - 1]}`;
}

/** A small drawing of a preset's rectangle on a screen. */
function PresetIcon({ rect }: { rect: RelativeRect }) {
  return (
    <svg viewBox="0 0 28 18" aria-hidden="true">
      <rect x=".75" y=".75" width="26.5" height="16.5" rx="2" fill="none" stroke="currentColor" strokeWidth="1.2" opacity=".5" />
      <rect x={2 + rect.x * 0.24} y={2 + rect.y * 0.14} width={Math.max(rect.width * 0.24 - 0.6, 1)} height={Math.max(rect.height * 0.14 - 0.6, 1)} rx="1" fill="currentColor" />
    </svg>
  );
}

interface CanvasProps {
  profile: Profile;
  layout: SavedLayout;
  live: Displays | null;
  platform: Platform;
  /** Apps App rules exclude here, from `useExcludedApps`. */
  excluded?: ExcludedApps;
  selected?: string | null;
  onSelect?: (placementId: string) => void;
  onDisplay?: (displayId: string) => void;
  mini?: boolean;
}

/** The displays of one setup drawn to scale and in position, with each window's rectangle. */
export function Canvas({ profile, layout, live, platform, excluded: excludedApps = new Set(), selected, onSelect, onDisplay, mini }: CanvasProps) {
  const displays = canvasDisplays(layout, live?.platform === platform ? live.displays : []);
  return (
    <div className={`canvas${mini ? " mini" : ""}`} data-platform={platform} aria-label={mini ? undefined : "Display layout"} aria-hidden={mini || undefined}>
      {displays.map((display) => (
        <div key={display.id} className={`disp${display.connected ? "" : " away"}`} style={{ left: `${display.left}%`, top: `${display.top}%`, width: `${display.width}%`, height: `${display.height}%` }}>
          <div className="scr">
            <div className="sysbar" />
            <div
              className="wa"
              role={onDisplay ? "button" : undefined}
              tabIndex={onDisplay ? -1 : undefined}
              aria-label={onDisplay ? `Move the window to ${display.name}` : undefined}
              onClick={(event) => {
                if (event.target === event.currentTarget) onDisplay?.(display.id);
              }}
            >
              {layout.placements.filter((placement) => placement.displayId === display.id).map((placement) => {
                const item = profile.items.find(({ id }) => id === placement.itemId);
                if (!item) return null;
                const excluded = isExcludedItem(excludedApps, platform, item);
                const style = { left: `${placement.rect.x}%`, top: `${placement.rect.y}%`, width: `${placement.rect.width}%`, height: `${placement.rect.height}%` };
                const suffix = excluded ? EXCLUDED_LABEL : placement.desk ?? "No workspace";
                const body = (
                  <>
                    <span className="wr-bar">{excluded ? <Icon name="exclude" /> : <><i /><i /><i /></>}{item.label}{!mini && ` · ${suffix}`}</span>
                    <span className="wr-body"><AppTile name={item.label} size={mini ? 14 : 20} /></span>
                  </>
                );
                return onSelect ? (
                  <button key={placement.id} type="button" className={`wrect${excluded ? " ex" : ""}${placement.id === selected ? " sel" : ""}`} style={style} aria-label={excluded ? `${item.label} window, ${EXCLUDED_LABEL}` : `${item.label} window`} aria-pressed={placement.id === selected} onClick={() => onSelect(placement.id)}>
                    {body}
                  </button>
                ) : (
                  <span key={placement.id} className={`wrect${excluded ? " ex" : ""}`} style={style}>{body}</span>
                );
              })}
            </div>
            <span className="dname">{display.name}</span>
          </div>
        </div>
      ))}
    </div>
  );
}

interface ArrangeProps {
  profile: Profile;
  displays: Displays | null;
  deskNames?: string[] | null;
  onChange: (profile: Profile, options?: { quiet?: boolean }) => void;
}

/**
 * Arrange windows: pick a display setup, pick an app, then a preset, and the
 * window's rectangle snaps into place. Exact percentages sit under a disclosure.
 */
export default function Arrange({ profile, displays, deskNames = null, onChange }: ArrangeProps) {
  const { platform, wayland } = useHost();
  const openAppRules = useOpenAppRules();
  const ids = useId();
  const layouts = profile.layouts ?? [];
  const mine = layouts.map((layout, index) => ({ layout, index })).filter(({ layout }) => layout.platform === platform);
  const connectedIds = displays?.displays.map((display) => display.id) ?? [];
  const [setup, setSetup] = useState(() => Math.max(0, mine.findIndex(({ layout }) => sameTopology(layout.displays, connectedIds))));
  const [selected, setSelected] = useState<string | null>(null);
  const current = mine[Math.min(setup, mine.length - 1)] ?? null;
  const placement = current?.layout.placements.find(({ id }) => id === selected) ?? null;
  const apps = appItemsForPlatform(profile, platform);
  const excludedApps = useExcludedApps(platform, apps);
  const excludedPlaced = current
    ? apps.filter((app) => isExcludedItem(excludedApps, platform, app) && current.layout.placements.some((p) => p.itemId === app.id))
    : [];
  const selectedItem = placement ? profile.items.find(({ id }) => id === placement.itemId) ?? null : null;
  const selectedExcluded = !!selectedItem && isExcludedItem(excludedApps, platform, selectedItem);

  if (platform === "linux" && wayland) {
    return (
      <>
        <div>
          <h3>Arrange windows</h3>
          <p className="sub">Wayland doesn't let apps move other apps' windows. If your desktop has a command for it, such as swaymsg or hyprctl, Nimble runs it after opening everything.</p>
        </div>
        <div className="chip-note"><Icon name="info" /><span>Nimble can't check where windows end up on Wayland, so it reports the command as run, not as placed.</span></div>
        <div className="target-fields">
          <CommandFields
            command={profile.waylandCommand ?? { mode: "shell", script: "", cwd: null, env: [], timeoutMs: 60000, maxOutputBytes: 65536 }}
            onChange={(command) => onChange({ ...profile, waylandCommand: command.mode === "shell" && !command.script.trim() ? null : command }, { quiet: true })}
          />
        </div>
      </>
    );
  }

  const setLayout = (next: SavedLayout, quiet = false) => {
    if (!current) return;
    onChange({ ...profile, layouts: layouts.map((layout, index) => (index === current.index ? next : layout)) }, { quiet });
  };
  const useConnected = () => {
    if (!displays?.displays.length) return;
    const existing = mine.findIndex(({ layout }) => sameTopology(layout.displays, connectedIds));
    if (existing >= 0) {
      setSetup(existing);
      return;
    }
    onChange({ ...profile, layouts: [...layouts, connectedSetup(platform, displays.displays)] });
    setSetup(mine.length);
  };
  const pickApp = (itemId: string) => {
    if (!current) return;
    const existing = current.layout.placements.find((p) => p.itemId === itemId);
    if (existing) {
      setSelected(existing.id);
      return;
    }
    const created: Placement = { id: crypto.randomUUID(), itemId, title: "", displayId: current.layout.displays[0], rect: { x: 0, y: 0, width: 50, height: 100 } };
    setLayout({ ...current.layout, placements: [...current.layout.placements, created] });
    setSelected(created.id);
  };
  const updatePlacement = (patch: Partial<Placement>, quiet = false) => {
    if (!current || !placement) return;
    setLayout({ ...current.layout, placements: current.layout.placements.map((p) => (p.id === placement.id ? { ...p, ...patch } : p)) }, quiet);
  };

  return (
    <>
      <div>
        <h3>Arrange windows</h3>
        <p className="sub">Optional. Save where each app's window goes for a set of displays. When you launch, Nimble uses the setup that matches the displays you have connected.</p>
      </div>
      <p className="sub">Workspace targets join the macOS manager's tiling layout; rectangles are only the per-display fallback. Capture saves live tree order, but Reapply does not rebuild a global cross-app order.</p>
      <WorkspacePicker label="Landing workspace" empty="No landing workspace" names={deskNames} value={profile.landingDesk} onChange={(landingDesk) => onChange({ ...profile, landingDesk })} />
      {current && ambiguousPlacements(profile, current.layout).size > 0 && <p className="msg bad">Some same-app windows need distinct, non-empty titles. Their placements are saved but skipped when running this bench.</p>}
      <div className="setups" role="tablist" aria-label="Display setups">
        {mine.map(({ layout }, index) => (
          <button key={index} type="button" role="tab" className="tab" aria-selected={index === setup} onClick={() => {
            setSetup(index);
            setSelected(null);
          }}>
            {layoutTopologyLabel(layout, displays?.displays ?? [])}
            <small>{sameTopology(layout.displays, connectedIds) ? "connected now" : plural(layout.displays.length, "display")}</small>
          </button>
        ))}
        <button type="button" className="btn sm" disabled={!displays?.displays.length} onClick={useConnected}>
          <Icon name="plus" />
          Use connected displays
        </button>
      </div>
      {displays?.unavailable && <div className="chip-note warn"><Icon name="warn" /><span>{displays.unavailable}</span></div>}
      {!current ? (
        <div className="chip-note"><Icon name="info" /><span>No display setups yet. Choose <b>Use connected displays</b> to start from the screens you have now, or skip this step and windows open wherever their apps put them.</span></div>
      ) : (
        <>
          <Canvas
            profile={profile}
            layout={current.layout}
            live={displays}
            platform={platform}
            excluded={excludedApps}
            selected={selected}
            onSelect={setSelected}
            onDisplay={(displayId) => placement && !selectedExcluded && updatePlacement({ displayId })}
          />
          {excludedPlaced.length > 0 && (
            <div className="notice warn" role="status">
              <Icon name="warn" />
              <span>
                <b>{joinNames(excludedPlaced.map((item) => item.label))} {excludedPlaced.length === 1 ? "is" : "are"} excluded.</b>{" "}
                Nimble opens {excludedPlaced.length === 1 ? "it" : "them"} but won't place {excludedPlaced.length === 1 ? "it" : "them"} here.{" "}
                {excludedPlaced.length === 1 ? "Its saved spot is" : "Their saved spots are"} kept.
                {openAppRules && <>{" "}<button type="button" className="link-btn" onClick={openAppRules}>Open App rules</button></>}
              </span>
            </div>
          )}
          <div className="arr-ctl">
            <div className="field">
              <span className="label">1 · Pick an app</span>
              <div className="place-apps">
                {apps.length ? apps.map((app) => {
                  const placed = current.layout.placements.find((p) => p.itemId === app.id);
                  const excluded = isExcludedItem(excludedApps, platform, app);
                  const on = !!placed && placed.id === selected;
                  return (
                    <button
                      key={app.id}
                      type="button"
                      className={`place-app${excluded ? " excluded" : ""}`}
                      aria-pressed={on}
                      disabled={excluded && !placed}
                      title={excluded ? EXCLUDED_LABEL : undefined}
                      onClick={() => pickApp(app.id)}
                    >
                      <AppTile name={app.label} size={22} />
                      {app.label}
                      <small>{excluded ? EXCLUDED_LABEL : placed ? layoutTopologyLabel({ ...current.layout, displays: [placed.displayId] }, displays?.displays ?? []) : "not placed"}</small>
                    </button>
                  );
                }) : <span className="faint">Add an app to place its window.</span>}
              </div>
            </div>
            <div className="field">
              <span className="label">2 · Choose where it goes</span>
              <div className="presets" role="group" aria-label="Where the window goes">
                {LAYOUT_PRESETS.map((preset) => (
                  <button
                    key={preset.name}
                    type="button"
                    className="preset"
                    aria-label={preset.name}
                    title={preset.name}
                    disabled={!placement || selectedExcluded}
                    aria-pressed={!!placement && presetOf(placement.rect)?.name === preset.name}
                    onClick={() => updatePlacement({ rect: preset.rect })}
                  >
                    <PresetIcon rect={preset.rect} />
                  </button>
                ))}
              </div>
              <p className="msg">{selectedExcluded ? `${EXCLUDED_LABEL}. Its saved spot is kept.` : placement ? "Click a display to move the window there." : "Pick an app first."}</p>
            </div>
          </div>
          {placement && !selectedExcluded && (
            <PlacementDestination placement={placement} layout={current.layout} displays={displays} names={deskNames} onChange={updatePlacement} />
          )}
          {placement && (
            <details className="exact-box">
              <summary>Exact position for {selectedItem?.label}</summary>
              <div className="exact">
                {(["x", "y", "width", "height"] as const).map((field) => (
                  <div className="field" key={field}>
                    <label htmlFor={`${ids}-${field}`}>{{ x: "Left %", y: "Top %", width: "Width %", height: "Height %" }[field]}</label>
                    <input
                      id={`${ids}-${field}`}
                      type="number"
                      min={field === "x" || field === "y" ? 0 : 1}
                      max={100}
                      disabled={selectedExcluded}
                      value={placement.rect[field]}
                      onChange={(e) => updatePlacement({ rect: updateRectField(placement.rect, field, Number(e.target.value)) }, true)}
                    />
                  </div>
                ))}
                <div className="field wide">
                  <label htmlFor={`${ids}-title`}>Window title (optional)</label>
                  <input id={`${ids}-title`} type="text" disabled={selectedExcluded} value={placement.title} placeholder="Leave empty when the app has one window" autoComplete="off" onChange={(e) => updatePlacement({ title: e.target.value }, true)} />
                </div>
                <div className="wide row">
                  <button type="button" className="btn sm" onClick={() => {
                    setLayout({ ...current.layout, placements: current.layout.placements.filter((p) => p.id !== placement.id) });
                    setSelected(null);
                  }}>
                    Remove from this layout
                  </button>
                </div>
              </div>
            </details>
          )}
          <div className="row">
            <button type="button" className="link-btn" onClick={() => {
              onChange({ ...profile, layouts: layouts.filter((_, index) => index !== current.index) });
              setSetup(0);
              setSelected(null);
            }}>
              Remove the {layoutTopologyLabel(current.layout, displays?.displays ?? [])} setup
            </button>
          </div>
        </>
      )}
    </>
  );
}

