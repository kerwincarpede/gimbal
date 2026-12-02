import { useEffect, useState, type CSSProperties, type ReactNode } from "react";
import "../app/settings.css";
import { Segmented, Switch } from "../app/controls";
import { useHost } from "../app/platform";
import { useToast } from "../app/toast";
import { highlight } from "./api";
import {
  rangeFill,
  COMPOSITOR_NAMES,
  PRESETS,
  applyPreset,
  hexOf,
  matchingPreset,
  parseIgnore,
  resetHighlight,
  waylandSnippet,
  type HighlightSettings,
  type HighlightSupport,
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

function Row({ title, hint, children }: { title: string; hint?: string; children: ReactNode }) {
  return (
    <div className="set-row">
      <div>
        <b>{title}</b>
        {hint && <p>{hint}</p>}
      </div>
      {children}
    </div>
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

/** The live preview: a desk with the focused window marked as the overlay draws it. */
function Preview({ settings, platform, small = false }: { settings: HighlightSettings; platform: string; small?: boolean }) {
  const focused = small ? { x: 18, y: 14, width: 64, height: 38 } : { x: 64, y: 44, width: 260, height: 140 };
  const other = small ? { x: 60, y: 6, width: 52, height: 30 } : { x: 230, y: 20, width: 200, height: 120 };
  return (
    <div className={small ? "focus-thumb" : "focus-preview"} aria-hidden={small || undefined} data-testid={small ? undefined : "focus-preview"}>
      <div className="focus-window other" style={other} />
      <Dim settings={settings} rect={focused} platform={platform} />
      <div className="focus-window" style={focused} />
      {/* After the window, so a mark inside or on its edge stays in view, as the overlay draws it. */}
      <Mark settings={{ ...settings, width: small ? Math.min(settings.width, 3) : settings.width }} rect={focused} deskColor="var(--c1)" signal={null} platform={platform} />
    </div>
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
        <Row title={`Draw it with ${name}`} hint={`Wayland doesn't let apps draw over other windows. Add this to your ${name} config to get the same mark from the compositor.`}>
          <button type="button" className="btn sm" onClick={copy}>Copy</button>
        </Row>
        <pre>{snippet}</pre>
      </section>
    );
  }
  return <p className="msg warn">The focus highlight isn't available on this system.</p>;
}

/** Focus: turn the focus highlight on, pick a design and tune it with a live preview. */
export default function FocusPage() {
  const { platform } = useHost();
  const toast = useToast();
  const [settings, save] = useHighlight();
  const [support, setSupport] = useState<HighlightSupport | null>(null);
  const [ignoreText, setIgnoreText] = useState<string | null>(null);

  useEffect(() => {
    highlight({ kind: "support" }).then(setSupport).catch(() => {});
  }, []);

  const replace = (next: HighlightSettings) => {
    save(next).catch((error: unknown) => toast(`Couldn't save: ${error instanceof Error ? error.message : String(error)}`, "warn"));
  };
  const change = (next: Partial<HighlightSettings>) => replace({ ...settings, ...next });
  const preset = matchingPreset(settings);
  const choice = colorChoice(settings.color);
  const drawn = support?.backend !== "wayland" && support?.backend !== "none";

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

      <div className="focus-presets" role="radiogroup" aria-label="Designs">
        {PRESETS.map((item) => (
          <button key={item.id} type="button" role="radio" aria-checked={preset === item.id} className="focus-preset" title={item.hint} onClick={() => replace(applyPreset(settings, item.id))}>
            <Preview settings={applyPreset(settings, item.id)} platform={platform} small />
            <span className="name">{item.name}</span>
            <span className="hint">{item.hint}</span>
          </button>
        ))}
      </div>

      <div className="focus-body">
        <div>
          <Preview settings={settings} platform={platform} />
          <p className="sub">{preset ? PRESETS.find((p) => p.id === preset)?.name : "Your own design"}</p>
          <button type="button" className="btn sm" onClick={() => replace(resetHighlight(settings))}>Reset</button>
        </div>

        <div className="focus-controls">
          <section className="set-group">
            <Row title="Mark">
              <Segmented<MarkKind> size="sm" label="Mark" value={settings.mark} onChange={(mark) => change({ mark })} options={[
                { value: "frame", label: "Frame" },
                { value: "aura", label: "Aura" },
                { value: "corners", label: "Corners" },
                { value: "tag", label: "Tag" },
                { value: "none", label: "None" },
              ]} />
            </Row>
            <Row title="Colour" hint={choice === "desk" ? "Each desk's own colour; windows on no desk use the accent." : undefined}>
              <span className="focus-color">
                <Segmented<ColorChoice> size="sm" label="Colour" value={choice} onChange={(next) => change({ color: next === "custom" ? hexOf(settings.color) : next })} options={[
                  { value: "accent", label: "Accent" },
                  { value: "system", label: "System" },
                  { value: "desk", label: "Desk" },
                  { value: "custom", label: "Custom" },
                ]} />
                {choice === "custom" && <input type="color" aria-label="Custom colour" value={hexOf(settings.color)} onChange={(event) => change({ color: event.target.value.toLowerCase() })} />}
              </span>
            </Row>
            <Row title="Blend" hint="How far the colour fades out from the edge.">
              <Range label="Blend" min={0} max={100} value={settings.blend} unit="%" onChange={(blend) => change({ blend })} />
            </Row>
            <Row title="Width">
              <Range label="Width" min={1} max={12} value={settings.width} unit=" px" onChange={(width) => change({ width })} />
            </Row>
            <Row title="Opacity">
              <Range label="Opacity" min={10} max={100} value={settings.opacity} unit="%" onChange={(opacity) => change({ opacity })} />
            </Row>
            <Row title="Roundness" hint={settings.roundness === "auto" ? "Matches the window's own corners." : undefined}>
              <span className="focus-round">
                <Switch label="Match the window's corners" checked={settings.roundness === "auto"} onChange={(auto) => change({ roundness: auto ? "auto" : 10 })} />
                {settings.roundness !== "auto" && <Range label="Roundness" min={0} max={24} value={settings.roundness} unit=" px" onChange={(roundness) => change({ roundness })} />}
              </span>
            </Row>
            <Row title="Placement">
              <Segmented<Placement> size="sm" label="Placement" value={settings.placement} onChange={(placement) => change({ placement })} options={[
                { value: "outside", label: "Outside" },
                { value: "center", label: "On the edge" },
                { value: "inside", label: "Inside" },
              ]} />
            </Row>
            <Row title="Dim other windows">
              <Range label="Dim other windows" min={0} max={60} value={settings.dimOthers} unit="%" onChange={(dimOthers) => change({ dimOthers })} />
            </Row>
            <Row title="Motion" hint="Under reduced motion, the mark always jumps.">
              <Segmented<Motion> size="sm" label="Motion" value={settings.motion} onChange={(motion) => change({ motion })} options={[
                { value: "jump", label: "Jump" },
                { value: "glide", label: "Glide" },
                { value: "flash", label: "Flash" },
              ]} />
            </Row>
          </section>

          <section className="set-group">
            <Row title="Signals" hint="Amber while a leader menu is open, dashed while window management is paused.">
              <Switch label="Signals" checked={settings.signals} onChange={(signals) => change({ signals })} />
            </Row>
            <Row title="Hide in full screen">
              <Switch label="Hide in full screen" checked={settings.hideInFullScreen} onChange={(hideInFullScreen) => change({ hideInFullScreen })} />
            </Row>
            <Row title="Skip these apps" hint="One per line: a bundle ID, program name or window class.">
              <textarea
                className="set-wide"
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
            </Row>
          </section>
        </div>
      </div>
    </div>
  );
}
