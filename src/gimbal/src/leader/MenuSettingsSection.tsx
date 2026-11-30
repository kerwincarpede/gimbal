import { useEffect, useRef, useState, type CSSProperties } from "react";
import { Segmented } from "../app/controls";
import { reducedMotion } from "../app/motion";
import { useHost } from "../app/platform";
import { leader as request } from "./api";
import { MAX_ROUNDNESS, MAX_SEE_THROUGH, SPOTS, type MenuMotion, type MenuScreen, type MenuSettings } from "./menuSettings";
import "./menuSettings.css";

const MOTIONS: { value: MenuMotion; label: string; text: string }[] = [
  { value: "lively", label: "Lively", text: "The menu springs open and its rows slide in." },
  { value: "calm", label: "Calm", text: "The menu fades in, with nothing sliding." },
  { value: "off", label: "Off", text: "The menu appears at once." },
];

/** Settings › Leader menu: where the menu opens and how its glass looks on this computer. */
export default function MenuSettingsSection() {
  const { wayland } = useHost();
  const [settings, setSettings] = useState<MenuSettings | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  // Dragging a slider changes the settings at every step. One save is in
  // flight at a time and only the newest change waits behind it, so the
  // backend stores them in the order they were made. `stored` is what the
  // backend last stored, which a failed save puts back.
  const stored = useRef<MenuSettings | null>(null);
  const saving = useRef(false);
  const waiting = useRef<MenuSettings | null>(null);

  useEffect(() => {
    request({ kind: "menuSettings" })
      .then((loaded) => {
        if (stored.current) return;
        stored.current = loaded;
        setSettings(loaded);
      })
      .catch((e: unknown) => setMessage(String(e)));
  }, []);

  const save = (next: MenuSettings) => {
    saving.current = true;
    request({ kind: "setMenuSettings", settings: next })
      .then((saved) => {
        stored.current = saved;
        if (!waiting.current) setSettings(saved);
      })
      .catch((e: unknown) => {
        if (waiting.current) return;
        if (stored.current) setSettings(stored.current);
        setMessage(String(e));
      })
      .finally(() => {
        saving.current = false;
        const pending = waiting.current;
        waiting.current = null;
        if (pending) save(pending);
      });
  };

  const change = (patch: Partial<MenuSettings>) => {
    if (!settings) return;
    const next = { ...settings, ...patch };
    if (!stored.current) stored.current = settings;
    setSettings(next);
    setMessage(null);
    if (saving.current) waiting.current = next;
    else save(next);
  };

  const motion = MOTIONS.find((option) => option.value === settings?.motion) ?? MOTIONS[0];
  return (
    <>
      <div>
        <h3>Leader menu</h3>
        <p className="sub">Where the menu opens and how it looks. These stay on this computer.</p>
      </div>
      {settings && (
        <section className="set-group">
          {wayland ? (
            <div className="set-row">
              <div>
                <b>Where it opens</b>
                <p>Wayland session. Your desktop decides where the menu opens and on which screen.</p>
              </div>
            </div>
          ) : (
            <>
              <div className="set-row">
                <div>
                  <b>Where it opens</b>
                  <p>{settings.place === "pointer" ? "Centred on the pointer, kept on its screen." : "Pick a spot on the screen."}</p>
                </div>
                <div className="mset-place" role="radiogroup" aria-label="Where the menu opens">
                  <div className="mset-spots">
                    {SPOTS.map((spot) => (
                      <button
                        key={spot.place}
                        type="button"
                        role="radio"
                        aria-checked={settings.place === spot.place}
                        aria-label={spot.label}
                        title={spot.label}
                        className="mset-spot"
                        onClick={() => change({ place: spot.place })}
                      />
                    ))}
                  </div>
                  <button type="button" role="radio" aria-checked={settings.place === "pointer"} className="btn sm mset-pointer" onClick={() => change({ place: "pointer" })}>
                    At the pointer
                  </button>
                </div>
              </div>
              <div className="set-row">
                <div>
                  <b>Screen</b>
                  <p>{settings.screen === "pointer" ? "The screen the pointer is on." : "Your main screen."}</p>
                </div>
                <Segmented<MenuScreen>
                  label="Screen"
                  size="sm"
                  value={settings.screen}
                  onChange={(screen) => change({ screen })}
                  options={[
                    { value: "pointer", label: "Pointer's screen" },
                    { value: "main", label: "Main screen" },
                  ]}
                />
              </div>
            </>
          )}
          <div className="set-row">
            <div>
              <b>See-through</b>
              <p>How much of what's behind shows through the glass.</p>
            </div>
            <Slider label="See-through" value={settings.seeThrough} max={MAX_SEE_THROUGH} step={5} unit="%" onChange={(seeThrough) => change({ seeThrough })} />
          </div>
          <div className="set-row">
            <div>
              <b>Roundness</b>
              <p>How round the menu's corners are.</p>
            </div>
            <Slider label="Roundness" value={settings.roundness} max={MAX_ROUNDNESS} step={2} unit=" px" onChange={(roundness) => change({ roundness })} />
          </div>
          <div className="set-row">
            <div>
              <b>Motion</b>
              <p>{motion.text}</p>
            </div>
            <Segmented<MenuMotion>
              label="Motion"
              size="sm"
              value={settings.motion}
              onChange={(next) => change({ motion: next })}
              options={MOTIONS.map((option) => ({ value: option.value, label: option.label }))}
            />
          </div>
        </section>
      )}
      {settings?.motion === "lively" && reducedMotion() && <p className="msg warn">Your system asks for less motion, so the menu moves as Calm.</p>}
      {message && <p className="msg bad" role="alert">{message}</p>}
    </>
  );
}

function Slider({ label, value, max, step, unit, onChange }: { label: string; value: number; max: number; step: number; unit: string; onChange: (value: number) => void }) {
  return (
    <span className="mset-slider">
      <input
        type="range"
        aria-label={label}
        aria-valuetext={`${value}${unit}`}
        min={0}
        max={max}
        step={step}
        value={value}
        style={{ "--p": `${(value / max) * 100}%` } as CSSProperties}
        onChange={(event) => onChange(Number(event.target.value))}
      />
      <output className="mono">{value}{unit}</output>
    </span>
  );
}
