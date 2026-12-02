import { useEffect, useId, useState, type CSSProperties, type FormEvent, type ReactNode } from "react";
import "../app/settings.css";
import { Segmented, Switch } from "../app/controls";
import { Icon } from "../app/icons";
import { useHost } from "../app/platform";
import { useToast } from "../app/toast";
import { highlight } from "./api";
import {
  rangeFill,
  COMPOSITOR_NAMES,
  MAX_PRESET_NAME,
  PRESETS,
  applyLook,
  currentChoice,
  customLook,
  deletePreset,
  hexOf,
  parseIgnore,
  presetNameProblem,
  radius,
  savePreset,
  tune,
  waylandSnippet,
  type Choice,
  type HighlightRect,
  type HighlightSettings,
  type HighlightSupport,
  type Look,
  type Mark as MarkKind,
  type Motion,
  type Placement,
} from "./highlight";
import Mark, { Dim } from "./Mark";
import { useHighlight } from "./useHighlight";

type ColorChoice = "accent" | "system" | "desk" | "custom";

function colorChoice(color: string): ColorChoice {
  return color === "accent" || color === "system" || color === "desk" ? color : "custom";
}

/** One setting: its name (and a hint) on the left, its control on the right. */
function Row({ title, hint, children }: { title: string; hint?: string; children: ReactNode }) {
  return (
    <div className="focus-row">
      <b>{title}</b>
      <div className="focus-control">{children}</div>
      {hint && <p>{hint}</p>}
    </div>
  );
}

function Group({ title, children }: { title: string; children: ReactNode }) {
  const id = useId();
  return (
    <section className="focus-group" aria-labelledby={id}>
      <h3 id={id} className="eyebrow">{title}</h3>
      <div className="set-group">{children}</div>
    </section>
  );
}

function Range({ label, min, max, step = 1, value, unit, onChange }: { label: string; min: number; max: number; step?: number; value: number; unit: string; onChange: (value: number) => void }) {
  return (
    <span className="focus-range">
      <input
        type="range"
        aria-label={label}
        min={min}
        max={max}
        step={step}
        value={value}
        // The track fills up to the thumb, as the app's other sliders do.
        style={{ "--p": `${rangeFill(value, min, max)}%` } as CSSProperties}
        onChange={(event) => onChange(Number(event.target.value))}
      />
      <output className="mono">{value}{unit}</output>
    </span>
  );
}

/** A window's place in the preview, as CSS. */
function placed(rect: HighlightRect): CSSProperties {
  return { left: rect.x, top: rect.y, width: rect.width, height: rect.height };
}

/** The live preview: a desk with the focused window marked as the overlay draws it. */
function Preview({ settings, platform, small = false }: { settings: HighlightSettings; platform: string; small?: boolean }) {
  const focused = small ? { x: 22, y: 18, width: 70, height: 42 } : { x: 70, y: 58, width: 270, height: 160 };
  const other = small ? { x: 66, y: 8, width: 56, height: 34 } : { x: 236, y: 26, width: 210, height: 130 };
  return (
    <div className={small ? "focus-thumb" : "focus-preview"} aria-hidden={small || undefined} data-testid={small ? undefined : "focus-preview"}>
      <div className="focus-window other" style={placed(other)} />
      <Dim settings={settings} rect={focused} platform={platform} />
      {/* Rounded as the mark is, as real windows are. */}
      <div className="focus-window" style={{ ...placed(focused), borderRadius: radius(settings, platform) }} data-testid={small ? undefined : "focus-window"} />
      {/* After the window, so a mark inside or on its edge stays in view, as the overlay draws it. */}
      <Mark settings={{ ...settings, width: small ? Math.min(settings.width, 3) : settings.width }} rect={focused} deskColor="var(--c1)" signal={null} platform={platform} />
    </div>
  );
}

interface CardProps {
  name: string;
  hint: string;
  look: Look;
  settings: HighlightSettings;
  platform: string;
  checked: boolean;
  badge?: string;
  onChoose: () => void;
  onDelete?: () => void;
}

/** A preset to choose: a small preview, its name and what it looks like. */
function PresetCard({ name, hint, look, settings, platform, checked, badge, onChoose, onDelete }: CardProps) {
  return (
    <div className="focus-preset" data-checked={checked || undefined}>
      <button type="button" role="radio" aria-checked={checked} aria-label={name} title={hint} onClick={onChoose}>
        <Preview settings={applyLook(settings, look)} platform={platform} small />
        <span className="name">
          {name}
          {badge && <span className="badge">{badge}</span>}
        </span>
        <span className="hint">{hint}</span>
      </button>
      {checked && <Icon name="check" className="focus-preset-check" />}
      {onDelete && (
        <button type="button" className="focus-preset-delete" aria-label={`Delete ${name}`} title="Delete this preset" onClick={onDelete}>
          <Icon name="trash" />
        </button>
      )}
    </div>
  );
}

function choiceName(choice: Choice): string {
  if (choice.kind === "preset") return PRESETS.find((preset) => preset.id === choice.id)?.name ?? "";
  if (choice.kind === "saved") return choice.name;
  return "Custom";
}

/** Names the current look as a preset of your own. */
function SaveForm({ settings, onSave, onCancel }: { settings: HighlightSettings; onSave: (name: string) => void; onCancel: () => void }) {
  const [name, setName] = useState("");
  const [tried, setTried] = useState(false);
  const problem = presetNameProblem(name);
  const replaces = settings.presets.some((preset) => preset.name.toLowerCase() === name.trim().toLowerCase());
  const submit = (event: FormEvent) => {
    event.preventDefault();
    setTried(true);
    if (!problem) onSave(name);
  };
  return (
    <form className="focus-save" onSubmit={submit} onKeyDown={(event) => event.key === "Escape" && onCancel()}>
      <input
        type="text"
        aria-label="Preset name"
        placeholder="Name this preset"
        maxLength={MAX_PRESET_NAME + 8}
        value={name}
        autoFocus
        onChange={(event) => setName(event.target.value)}
      />
      <button type="submit" className="btn sm ink">{replaces ? "Replace" : "Save"}</button>
      <button type="button" className="btn sm ghost" onClick={onCancel}>Cancel</button>
      {tried && problem && <p className="msg warn" role="alert">{problem}</p>}
      {!problem && replaces && <p className="msg">Replaces your preset of the same name.</p>}
    </form>
  );
}

/** Where the highlight cannot be drawn: a Wayland snippet to copy, or a note. */
function SupportNote({ support, settings }: { support: HighlightSupport | null; settings: HighlightSettings }) {
  const toast = useToast();
  if (!support || support.backend === "macos" || support.backend === "windows") return null;
  if (support.backend === "x11") {
    return support.composited ? null : <p className="msg info">No compositor is running, so the mark is drawn solid, without glow or fading.</p>;
  }
  if (support.backend === "wayland") {
    const snippet = waylandSnippet(support.compositor, settings);
    if (!snippet || !support.compositor) {
      return <p className="msg warn">Wayland doesn't let apps draw over other windows. Your compositor's own focus border is the way to mark the focused window.</p>;
    }
    const name = COMPOSITOR_NAMES[support.compositor];
    const copy = () => {
      navigator.clipboard
        .writeText(snippet)
        .then(() => toast("Copied", "ok"))
        .catch(() => toast("Couldn't copy. Select the text and copy it instead.", "warn"));
    };
    return (
      <section className="set-group focus-snippet" aria-label={`${name} snippet`}>
        <div className="set-row">
          <div>
            <b>Draw it with {name}</b>
            <p>Wayland doesn't let apps draw over other windows. Add this to your {name} config to get the same mark from the compositor.</p>
          </div>
          <button type="button" className="btn sm" onClick={copy}>Copy</button>
        </div>
        <pre>{snippet}</pre>
      </section>
    );
  }
  return <p className="msg warn">The focus highlight isn't available on this system.</p>;
}

/** Focus: turn the focus highlight on, pick a preset and tune it with a live preview. */
export default function FocusPage() {
  const { platform } = useHost();
  const toast = useToast();
  const [settings, save] = useHighlight();
  const [support, setSupport] = useState<HighlightSupport | null>(null);
  const [ignoreText, setIgnoreText] = useState<string | null>(null);
  const [naming, setNaming] = useState(false);

  useEffect(() => {
    highlight({ kind: "support" }).then(setSupport).catch(() => {});
  }, []);

  const replace = (next: HighlightSettings) => {
    save(next).catch((error: unknown) => toast(`Couldn't save: ${error instanceof Error ? error.message : String(error)}`, "warn"));
  };
  const change = (next: Partial<HighlightSettings>) => replace({ ...settings, ...next });
  const shape = (next: Partial<Look>) => replace(tune(settings, next));
  const choice = currentChoice(settings);
  const custom = customLook(settings);
  const colour = colorChoice(settings.color);
  const drawn = support?.backend !== "wayland" && support?.backend !== "none";
  const card = { settings, platform };

  return (
    <div className="focus-page">
      <div className="focus-head">
        <div>
          <h1>Focus</h1>
          <p className="sub">Mark the window you're typing into, so you always know where your keys go.</p>
        </div>
        <Switch label="Highlight the focused window" checked={settings.enabled} disabled={!drawn && support !== null} onChange={(enabled) => change({ enabled })} />
      </div>

      <SupportNote support={support} settings={settings} />

      <section className="focus-section" aria-labelledby="focus-presets">
        <div>
          <h2 id="focus-presets">Presets</h2>
          <p className="sub">Start from a preset, then adjust it below. Your changes stay under Custom, so trying a preset never loses them.</p>
        </div>
        <div className="focus-presets" role="radiogroup" aria-label="Presets">
          {PRESETS.map((preset) => (
            <PresetCard
              key={preset.id}
              {...card}
              name={preset.name}
              hint={preset.hint}
              look={preset.look}
              badge={preset.id === "frame" ? "Default" : undefined}
              checked={choice.kind === "preset" && choice.id === preset.id}
              onChoose={() => replace(applyLook(settings, preset.look))}
            />
          ))}
          {settings.presets.map((preset) => (
            <PresetCard
              key={`saved:${preset.name}`}
              {...card}
              name={preset.name}
              hint="Your own preset."
              look={preset}
              checked={choice.kind === "saved" && choice.name === preset.name}
              onChoose={() => replace(applyLook(settings, preset))}
              onDelete={() => {
                replace(deletePreset(settings, preset.name));
                toast(`Deleted ${preset.name}`, "ok");
              }}
            />
          ))}
          {custom && (
            <PresetCard
              {...card}
              name="Custom"
              hint={choice.kind === "custom" ? "Your changes. Save them to keep them as a preset." : "Your last changes, kept while you try presets."}
              look={custom}
              checked={choice.kind === "custom"}
              onChoose={() => replace(applyLook(settings, custom))}
            />
          )}
        </div>
      </section>

      <div className="focus-body">
        <div className="focus-stage">
          <Preview settings={settings} platform={platform} />
          <div className="focus-now">
            <span>
              Showing <b>{choiceName(choice)}</b>
            </span>
            {choice.kind === "custom" && !naming && (
              <button type="button" className="btn sm" onClick={() => setNaming(true)}>
                <Icon name="plus" />
                Save as preset
              </button>
            )}
          </div>
          {naming && (
            <SaveForm
              settings={settings}
              onCancel={() => setNaming(false)}
              onSave={(name) => {
                replace(savePreset(settings, name));
                setNaming(false);
                toast(`Saved ${name.trim()}`, "ok");
              }}
            />
          )}
        </div>

        <div className="focus-controls">
          <Group title="Shape">
            <Row title="Style">
              <Segmented<MarkKind> size="sm" label="Style" value={settings.mark} onChange={(mark) => shape({ mark })} options={[
                { value: "frame", label: "Frame" },
                { value: "aura", label: "Aura" },
                { value: "corners", label: "Corners" },
                { value: "tag", label: "Tag" },
                { value: "none", label: "None" },
              ]} />
            </Row>
            <Row title="Width">
              <Range label="Width" min={1} max={12} value={settings.width} unit=" px" onChange={(width) => shape({ width })} />
            </Row>
            <Row title="Roundness" hint={settings.roundness === "auto" ? "Follows the window's own corners." : undefined}>
              <span className="focus-round">
                <label className="focus-inline">
                  <Switch label="Match the window's corners" checked={settings.roundness === "auto"} onChange={(auto) => shape({ roundness: auto ? "auto" : 16 })} />
                  <span aria-hidden="true">Match window</span>
                </label>
                {settings.roundness !== "auto" && <Range label="Roundness" min={0} max={24} value={settings.roundness} unit=" px" onChange={(roundness) => shape({ roundness })} />}
              </span>
            </Row>
            <Row title="Placement">
              <Segmented<Placement> size="sm" label="Placement" value={settings.placement} onChange={(placement) => shape({ placement })} options={[
                { value: "outside", label: "Outside" },
                { value: "center", label: "On the edge" },
                { value: "inside", label: "Inside" },
              ]} />
            </Row>
          </Group>

          <Group title="Colour">
            <Row title="Colour" hint={colour === "desk" ? "Each desk's own colour; windows on no desk use the accent." : undefined}>
              <span className="focus-color">
                <Segmented<ColorChoice> size="sm" label="Colour" value={colour} onChange={(next) => shape({ color: next === "custom" ? hexOf(settings.color) : next })} options={[
                  { value: "accent", label: "Accent" },
                  { value: "system", label: "System" },
                  { value: "desk", label: "Desk" },
                  { value: "custom", label: "Custom" },
                ]} />
                {colour === "custom" && <input type="color" aria-label="Custom colour" value={hexOf(settings.color)} onChange={(event) => shape({ color: event.target.value.toLowerCase() })} />}
              </span>
            </Row>
            <Row title="Opacity">
              <Range label="Opacity" min={10} max={100} value={settings.opacity} unit="%" onChange={(opacity) => shape({ opacity })} />
            </Row>
            <Row title="Blend" hint="How far the colour fades out from the edge.">
              <Range label="Blend" min={0} max={100} value={settings.blend} unit="%" onChange={(blend) => shape({ blend })} />
            </Row>
          </Group>

          <Group title="Effects">
            <Row title="Dim others" hint="Darkens every other window.">
              <Range label="Dim other windows" min={0} max={60} value={settings.dimOthers} unit="%" onChange={(dimOthers) => shape({ dimOthers })} />
            </Row>
            <Row title="Motion" hint="How the mark moves to the next window. Under reduced motion it always jumps.">
              <Segmented<Motion> size="sm" label="Motion" value={settings.motion} onChange={(motion) => shape({ motion })} options={[
                { value: "jump", label: "Jump" },
                { value: "glide", label: "Glide" },
                { value: "flash", label: "Flash" },
              ]} />
            </Row>
          </Group>

          <Group title="When it shows">
            <Row title="Signals" hint="Amber while a leader menu is open, dashed while window management is paused.">
              <Switch label="Signals" checked={settings.signals} onChange={(signals) => change({ signals })} />
            </Row>
            <Row title="Full screen" hint="No mark over a full-screen window.">
              <Switch label="Hide in full screen" checked={settings.hideInFullScreen} onChange={(hideInFullScreen) => change({ hideInFullScreen })} />
            </Row>
            <Row title="While moving" hint="Hide the mark while the window is dragged or resized, and show it again once it stops.">
              <Switch label="Hide while moving" checked={settings.hideWhileMoving} onChange={(hideWhileMoving) => change({ hideWhileMoving })} />
            </Row>
            <div className="focus-row focus-wide">
              <b>Skip these apps</b>
              <p>One per line: a bundle ID, program name or window class. Dialogs and system prompts are always skipped.</p>
              <textarea
                aria-label="Skip these apps"
                rows={3}
                value={ignoreText ?? settings.ignore.join("\n")}
                onChange={(event) => setIgnoreText(event.target.value)}
                onBlur={() => {
                  if (ignoreText === null) return;
                  const ignore = parseIgnore(ignoreText);
                  setIgnoreText(null);
                  if (ignore.join("\n") !== settings.ignore.join("\n")) change({ ignore });
                }}
              />
            </div>
          </Group>
        </div>
      </div>
    </div>
  );
}
