import { useEffect, useState } from "react";
import { runtime } from "../runtime/api";
import {
  PLATFORMS,
  PLATFORM_NAMES,
  type CommandSpec,
  type EnvVar,
  type Platform,
} from "../runtime/types";
import type { Displays, Placement, Profile, SavedLayout } from "./api";
import {
  LAYOUT_PRESETS,
  appItemsForPlatform,
  buildDisplayPreview,
  displayLabel,
  layoutTopologyLabel,
  sameTopology,
  updateRectField,
} from "./layouts";

interface Props {
  profile: Profile;
  platform: Platform;
  shownPlatform: Platform;
  onPlatformChange: (platform: Platform) => void;
  displays: Displays | null;
  onRefreshDisplays: () => void;
  onChange: (profile: Profile) => void;
}

const DEFAULT_WAYLAND_COMMAND: CommandSpec = {
  mode: "argv",
  program: "",
  args: [],
  cwd: null,
  env: [],
  timeoutMs: 60000,
  maxOutputBytes: 65536,
};

/** Visual display-topology and window-placement editor for one profile. */
export default function LayoutEditor({
  profile,
  platform,
  shownPlatform,
  onPlatformChange,
  displays,
  onRefreshDisplays,
  onChange,
}: Props) {
  const layouts = profile.layouts ?? [];
  const platformLayouts = layouts
    .map((layout, index) => ({ layout, index }))
    .filter(({ layout }) => layout.platform === shownPlatform);
  const [selectedIndex, setSelectedIndex] = useState<number>(0);
  const [selectedPlacement, setSelectedPlacement] = useState<string | null>(null);
  const [manualDisplayId, setManualDisplayId] = useState("");
  const [manualDisplayName, setManualDisplayName] = useState("");

  const activeEntry = platformLayouts[Math.min(selectedIndex, Math.max(0, platformLayouts.length - 1))] ?? null;
  const appItems = appItemsForPlatform(profile, shownPlatform);
  const isCurrentPlatform = shownPlatform === platform;
  const liveDisplays = isCurrentPlatform && displays ? displays.displays : [];

  const updateLayouts = (nextLayouts: SavedLayout[]) => {
    onChange({ ...profile, layouts: nextLayouts });
  };

  const updateActiveLayout = (updater: (layout: SavedLayout) => SavedLayout) => {
    if (!activeEntry) return;
    updateLayouts(layouts.map((item, idx) => (idx === activeEntry.index ? updater(item) : item)));
  };

  const useConnectedDisplays = () => {
    if (!displays || displays.displays.length === 0) return;
    const ids = displays.displays.map((d) => d.id);
    const names = Object.fromEntries(displays.displays.map((d) => [d.id, d.name]));
    const existingPos = platformLayouts.findIndex(({ layout }) => sameTopology(layout.displays, ids));
    if (existingPos >= 0) {
      setSelectedIndex(existingPos);
      return;
    }
    const next: SavedLayout = {
      platform: shownPlatform,
      displays: ids,
      displayNames: names,
      placements: [],
    };
    updateLayouts([...layouts, next]);
    setSelectedIndex(platformLayouts.length);
  };

  const addManualSetup = () => {
    const id = manualDisplayId.trim();
    if (!id) return;
    const name = manualDisplayName.trim() || id;
    if (activeEntry && !activeEntry.layout.displays.includes(id)) {
      updateActiveLayout((layout) => ({
        ...layout,
        displays: [...layout.displays, id],
        displayNames: { ...(layout.displayNames ?? {}), [id]: name },
      }));
    } else if (!activeEntry) {
      const next: SavedLayout = {
        platform: shownPlatform,
        displays: [id],
        displayNames: { [id]: name },
        placements: [],
      };
      updateLayouts([...layouts, next]);
      setSelectedIndex(platformLayouts.length);
    }
    setManualDisplayId("");
    setManualDisplayName("");
  };

  const addNewManualTopology = () => {
    const id = manualDisplayId.trim();
    if (!id) return;
    const name = manualDisplayName.trim() || id;
    const next: SavedLayout = {
      platform: shownPlatform,
      displays: [id],
      displayNames: { [id]: name },
      placements: [],
    };
    updateLayouts([...layouts, next]);
    setSelectedIndex(platformLayouts.length);
    setManualDisplayId("");
    setManualDisplayName("");
  };

  const removeActiveSetup = () => {
    if (!activeEntry) return;
    updateLayouts(layouts.filter((_, idx) => idx !== activeEntry.index));
    setSelectedIndex(0);
    setSelectedPlacement(null);
  };

  const addPlacement = () => {
    if (!activeEntry || appItems.length === 0 || activeEntry.layout.displays.length === 0) return;
    const placement: Placement = {
      id: crypto.randomUUID(),
      itemId: appItems[0].id,
      title: "",
      displayId: activeEntry.layout.displays[0],
      rect: { x: 0, y: 0, width: 50, height: 100 },
    };
    updateActiveLayout((layout) => ({
      ...layout,
      placements: [...layout.placements, placement],
    }));
    setSelectedPlacement(placement.id);
  };

  const updatePlacement = (id: string, patch: Partial<Placement>) => {
    updateActiveLayout((layout) => ({
      ...layout,
      placements: layout.placements.map((item) => (item.id === id ? { ...item, ...patch } : item)),
    }));
  };

  const removePlacement = (id: string) => {
    updateActiveLayout((layout) => ({
      ...layout,
      placements: layout.placements.filter((item) => item.id !== id),
    }));
    if (selectedPlacement === id) setSelectedPlacement(null);
  };

  const previewBoxes = activeEntry
    ? buildDisplayPreview(activeEntry.layout, liveDisplays, isCurrentPlatform)
    : [];

  return (
    <section className="layout-section" aria-label="Window layouts">
      <div className="workspace-row workspace-heading">
        <h4>Window layouts</h4>
        <div className="workspace-row">
          <div role="tablist" className="seg" aria-label="Layout platform">
            {PLATFORMS.map((p) => (
              <button
                key={p}
                role="tab"
                type="button"
                aria-selected={p === shownPlatform}
                onClick={() => {
                  onPlatformChange(p);
                  setSelectedIndex(0);
                  setSelectedPlacement(null);
                }}
              >
                {PLATFORM_NAMES[p]}
              </button>
            ))}
          </div>
          {isCurrentPlatform && (
            <button type="button" onClick={onRefreshDisplays}>
              Refresh displays
            </button>
          )}
        </div>
      </div>

      {isCurrentPlatform && displays?.unavailable && (
        <div className="layout-notice" role="status">
          <strong>{displays.wayland ? "Wayland session detected" : "Placement capability notice"}</strong>
          <p>{displays.unavailable}</p>
        </div>
      )}

      {isCurrentPlatform && displays && displays.displays.length > 0 && (
        <div className="workspace-row">
          <span className="workspace-item-status">
            Connected: {displays.displays.map((d) => `${d.name} (${d.workArea.width}×${d.workArea.height}${d.primary ? ", primary" : ""})`).join(", ")}
          </span>
          <button type="button" onClick={useConnectedDisplays}>
            Use connected displays
          </button>
        </div>
      )}

      <div className="layout-setup-bar">
        {platformLayouts.length > 0 && (
          <div className="workspace-row" role="tablist" aria-label="Saved display setups">
            {platformLayouts.map(({ layout }, idx) => (
              <button
                key={`${layout.platform}-${idx}`}
                role="tab"
                type="button"
                aria-selected={idx === Math.min(selectedIndex, platformLayouts.length - 1)}
                onClick={() => {
                  setSelectedIndex(idx);
                  setSelectedPlacement(null);
                }}
              >
                {layoutTopologyLabel(layout, liveDisplays)}
              </button>
            ))}
            <button type="button" onClick={removeActiveSetup}>
              Remove setup
            </button>
          </div>
        )}

        <div className="layout-manual-display">
          <label>
            Display ID
            <input
              value={manualDisplayId}
              placeholder={shownPlatform === "linux" ? "DP-1 or HDMI-1" : shownPlatform === "macos" ? "Display UUID" : "Display device ID"}
              onChange={(event) => setManualDisplayId(event.target.value)}
            />
          </label>
          <label>
            Display label
            <input
              value={manualDisplayName}
              placeholder="Desk monitor"
              onChange={(event) => setManualDisplayName(event.target.value)}
            />
          </label>
          <div className="workspace-row">
            <button type="button" disabled={!manualDisplayId.trim()} onClick={addManualSetup}>
              {activeEntry ? "Add display to setup" : "Add display setup"}
            </button>
            {activeEntry && (
              <button type="button" disabled={!manualDisplayId.trim()} onClick={addNewManualTopology}>
                New setup
              </button>
            )}
          </div>
        </div>
      </div>

      {!activeEntry && appItems.length === 0 && (
        <p className="workspace-item-status">
          Add an Application item for {PLATFORM_NAMES[shownPlatform]} above to place its windows.
        </p>
      )}

      {activeEntry && (
        <div className="layout-topology">
          <div className="layout-canvas" aria-label="Display layout preview">
            {previewBoxes.map((box) => {
              const boxPlacements = activeEntry.layout.placements.filter((p) => p.displayId === box.id);
              return (
                <div
                  key={box.id}
                  className={`layout-display-box${box.connected ? "" : " is-disconnected"}`}
                  style={{
                    left: `${box.left}%`,
                    top: `${box.top}%`,
                    width: `${box.width}%`,
                    height: `${box.height}%`,
                  }}
                >
                  <div className="layout-display-header">
                    <span>{box.name}</span>
                    {box.primary && <span className="layout-badge">Primary</span>}
                    {!box.connected && <span className="layout-badge is-warn">Disconnected</span>}
                    {box.workAreaText && <span className="workspace-item-status">{box.workAreaText}</span>}
                  </div>
                  <div className="layout-work-area">
                    {boxPlacements.map((placement) => {
                      const item = profile.items.find(({ id }) => id === placement.itemId);
                      const label = placement.title.trim()
                        ? `${item?.label || "App"} — ${placement.title.trim()}`
                        : item?.label || "App";
                      return (
                        <button
                          key={placement.id}
                          type="button"
                          className={`layout-window-box${selectedPlacement === placement.id ? " is-selected" : ""}`}
                          style={{
                            left: `${placement.rect.x}%`,
                            top: `${placement.rect.y}%`,
                            width: `${placement.rect.width}%`,
                            height: `${placement.rect.height}%`,
                          }}
                          onClick={() => setSelectedPlacement(placement.id)}
                        >
                          <span>{label}</span>
                        </button>
                      );
                    })}
                  </div>
                </div>
              );
            })}
          </div>

          <div className="workspace-row workspace-heading">
            <span className="workspace-item-status">
              {appItems.length === 0
                ? `Add an Application item for ${PLATFORM_NAMES[shownPlatform]} above to place its windows.`
                : `${activeEntry.layout.placements.length} placement${activeEntry.layout.placements.length === 1 ? "" : "s"} in this setup`}
            </span>
            <button type="button" disabled={appItems.length === 0} onClick={addPlacement}>
              Add placement
            </button>
          </div>

          <ol className="workspace-list">
            {activeEntry.layout.placements.map((placement, index) => {
              const label = profile.items.find(({ id }) => id === placement.itemId)?.label || `Placement ${index + 1}`;
              return (
                <li
                  key={placement.id}
                  className={`workspace-item layout-placement-card${selectedPlacement === placement.id ? " is-selected" : ""}`}
                >
                  <div className="workspace-row workspace-heading">
                    <strong>{label}</strong>
                    <button
                      type="button"
                      aria-label={`Remove placement ${index + 1}`}
                      onClick={() => removePlacement(placement.id)}
                    >
                      Remove
                    </button>
                  </div>

                  <div className="layout-placement-grid">
                    <label>
                      Application
                      <select
                        value={placement.itemId}
                        onChange={(event) => updatePlacement(placement.id, { itemId: event.target.value })}
                      >
                        {!appItems.some((item) => item.id === placement.itemId) && (
                          <option value={placement.itemId}>Unavailable application item</option>
                        )}
                        {appItems.map((item) => (
                          <option key={item.id} value={item.id}>
                            {item.label || item.id}
                          </option>
                        ))}
                      </select>
                    </label>

                    <label>
                      Window title (exact, optional)
                      <input
                        value={placement.title}
                        placeholder="Leave blank for single-window apps"
                        onChange={(event) => updatePlacement(placement.id, { title: event.target.value })}
                      />
                    </label>

                    <label>
                      Display target
                      <select
                        value={placement.displayId}
                        onChange={(event) => updatePlacement(placement.id, { displayId: event.target.value })}
                      >
                        {activeEntry.layout.displays.map((id) => (
                          <option key={id} value={id}>
                            {displayLabel(id, activeEntry.layout, liveDisplays)}
                          </option>
                        ))}
                      </select>
                    </label>
                  </div>

                  <div className="workspace-row" aria-label="Placement presets">
                    {LAYOUT_PRESETS.map((preset) => (
                      <button
                        key={preset.name}
                        type="button"
                        className="layout-preset-btn"
                        aria-pressed={
                          placement.rect.x === preset.rect.x &&
                          placement.rect.y === preset.rect.y &&
                          placement.rect.width === preset.rect.width &&
                          placement.rect.height === preset.rect.height
                        }
                        onClick={() => updatePlacement(placement.id, { rect: preset.rect })}
                      >
                        {preset.name}
                      </button>
                    ))}
                  </div>

                  <div className="layout-rect-grid">
                    <label>
                      Left (%)
                      <input
                        type="number"
                        min={0}
                        max={100}
                        value={placement.rect.x}
                        onChange={(event) =>
                          updatePlacement(placement.id, {
                            rect: updateRectField(placement.rect, "x", Number(event.target.value)),
                          })
                        }
                      />
                    </label>
                    <label>
                      Top (%)
                      <input
                        type="number"
                        min={0}
                        max={100}
                        value={placement.rect.y}
                        onChange={(event) =>
                          updatePlacement(placement.id, {
                            rect: updateRectField(placement.rect, "y", Number(event.target.value)),
                          })
                        }
                      />
                    </label>
                    <label>
                      Width (%)
                      <input
                        type="number"
                        min={1}
                        max={100}
                        value={placement.rect.width}
                        onChange={(event) =>
                          updatePlacement(placement.id, {
                            rect: updateRectField(placement.rect, "width", Number(event.target.value)),
                          })
                        }
                      />
                    </label>
                    <label>
                      Height (%)
                      <input
                        type="number"
                        min={1}
                        max={100}
                        value={placement.rect.height}
                        onChange={(event) =>
                          updatePlacement(placement.id, {
                            rect: updateRectField(placement.rect, "height", Number(event.target.value)),
                          })
                        }
                      />
                    </label>
                  </div>
                </li>
              );
            })}
          </ol>
        </div>
      )}

      {shownPlatform === "linux" && (
        <WaylandCommandSection
          command={profile.waylandCommand ?? null}
          onChange={(waylandCommand) => onChange({ ...profile, waylandCommand })}
        />
      )}
    </section>
  );
}

function parseEnv(text: string): EnvVar[] {
  return text
    .split("\n")
    .filter((line) => line)
    .map((line) => {
      const at = line.indexOf("=");
      return at < 0 ? { name: line, value: "" } : { name: line.slice(0, at), value: line.slice(at + 1) };
    });
}

function formatEnv(env: EnvVar[]): string {
  return env.map((v) => `${v.name}=${v.value}`).join("\n");
}

function sameEnv(a: EnvVar[], b: EnvVar[]): boolean {
  return a.length === b.length && a.every((v, i) => v.name === b[i].name && v.value === b[i].value);
}

function WaylandCommandSection({
  command,
  onChange,
}: {
  command: CommandSpec | null;
  onChange: (command: CommandSpec | null) => void;
}) {
  const [trusted, setTrusted] = useState(false);
  const [envText, setEnvText] = useState(() => (command ? formatEnv(command.env) : ""));

  if (command && !sameEnv(parseEnv(envText), command.env)) {
    setEnvText(formatEnv(command.env));
  }

  useEffect(() => {
    if (!command) return;
    let current = true;
    runtime({ kind: "isTrusted", command })
      .then((value) => {
        if (current) setTrusted(value);
      })
      .catch(() => {
        if (current) setTrusted(false);
      });
    return () => {
      current = false;
    };
  }, [command]);

  const toggleTrust = (next: boolean) => {
    if (!command) return;
    runtime({ kind: "setTrust", command, trusted: next })
      .then(setTrusted)
      .catch(() => setTrusted(false));
  };

  return (
    <div className="workspace-item layout-wayland">
      <div className="workspace-row workspace-heading">
        <div>
          <strong>Wayland compositor command</strong>
          <p className="workspace-item-status">
            Wayland does not allow generic native window placement. Add an optional trusted command (for example, a compositor CLI) to arrange windows on Wayland.
          </p>
        </div>
        {command ? (
          <button type="button" onClick={() => onChange(null)}>
            Remove Wayland command
          </button>
        ) : (
          <button type="button" onClick={() => onChange({ ...DEFAULT_WAYLAND_COMMAND })}>
            Add Wayland command
          </button>
        )}
      </div>

      {command && (
        <div className="workspace-item-fields">
          <label>
            Wayland command mode
            <select
              value={command.mode}
              onChange={(event) => {
                const base = {
                  cwd: command.cwd,
                  env: command.env,
                  timeoutMs: command.timeoutMs,
                  maxOutputBytes: command.maxOutputBytes,
                };
                onChange(
                  event.target.value === "shell"
                    ? { ...base, mode: "shell", script: "" }
                    : { ...base, mode: "argv", program: "", args: [] },
                );
              }}
            >
              <option value="argv">Program and arguments</option>
              <option value="shell">Shell script</option>
            </select>
          </label>

          {command.mode === "argv" ? (
            <>
              <label>
                Wayland program
                <input
                  value={command.program}
                  placeholder="swaymsg or hyprctl"
                  onChange={(event) => onChange({ ...command, program: event.target.value })}
                />
              </label>
              <label>
                Wayland arguments, one per line
                <textarea
                  value={command.args.join("\n")}
                  onChange={(event) =>
                    onChange({ ...command, args: event.target.value ? event.target.value.split("\n") : [] })
                  }
                />
              </label>
            </>
          ) : (
            <label>
              Wayland script
              <textarea
                value={command.script}
                onChange={(event) => onChange({ ...command, script: event.target.value })}
              />
            </label>
          )}

          <label>
            Wayland working folder
            <input
              value={command.cwd ?? ""}
              onChange={(event) => onChange({ ...command, cwd: event.target.value || null })}
            />
          </label>

          <label>
            Wayland environment, one NAME=value per line
            <textarea
              value={envText}
              onChange={(event) => {
                setEnvText(event.target.value);
                onChange({ ...command, env: parseEnv(event.target.value) });
              }}
            />
          </label>

          <div className="layout-rect-grid">
            <label>
              Wayland timeout (ms)
              <input
                type="number"
                value={command.timeoutMs}
                onChange={(event) => onChange({ ...command, timeoutMs: Number(event.target.value) })}
              />
            </label>
            <label>
              Wayland output kept (bytes)
              <input
                type="number"
                value={command.maxOutputBytes}
                onChange={(event) => onChange({ ...command, maxOutputBytes: Number(event.target.value) })}
              />
            </label>
          </div>

          <label className="check">
            <input
              type="checkbox"
              checked={trusted}
              onChange={(event) => toggleTrust(event.target.checked)}
            />
            Trust Wayland command
          </label>
          <p className="hint">
            Gimbal runs a Wayland command only after you trust it. Editing or importing it needs trust again.
          </p>
        </div>
      )}
    </div>
  );
}
