import { useEffect, useRef, useState, type CSSProperties } from "react";
import FileText from "../app/FileText";
import { Segmented, Switch } from "../app/controls";
import { reducedMotion } from "../app/motion";
import { useHost } from "../app/platform";
import { leader as request } from "./api";
import { MAX_ROUNDNESS, MAX_SEE_THROUGH, SPOTS, STYLES, type MenuMotion, type MenuScreen, type MenuSettings, type MenuStyle } from "./menuSettings";
import { useAutosave } from "./useAutosave";
import "./menuSettings.css";

const MOTIONS: { value: MenuMotion; label: string; text: string }[] = [
  { value: "lively", label: "Lively", text: "The menu springs open and its rows slide in." },
  { value: "calm", label: "Calm", text: "The menu fades in, with nothing sliding." },
  { value: "off", label: "Off", text: "The menu appears at once." },
];

/** Settings › Leader menu: where the menu opens, how its glass looks and how Leader Cuts saves on this computer. */
export default function MenuSettingsSection() {
  const { platform, wayland } = useHost();
  const [autosave, setAutosave] = useAutosave();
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
  const style = STYLES.find((option) => option.style === settings?.style) ?? STYLES[0];
  return (
    <>
      <div>
        <h3>Leader menu</h3>
        <p className="sub">Where the menu opens, how it looks and how Leader Cuts saves. These stay on this computer.</p>
      </div>
      {settings && (
        <section className="set-group">
          <div className="set-row">
            <div>
              <b>Style</b>
              <p>{style.text}</p>
            </div>
            <div className="mset-styles" role="radiogroup" aria-label="Style">
              {STYLES.map((option) => (
                <button
                  key={option.style}
                  type="button"
                  role="radio"
                  aria-checked={settings.style === option.style}
                  className="mset-style"
                  onClick={() => change({ style: option.style })}
                >
                  <StylePicture style={option.style} />
                  {option.label}
                </button>
              ))}
            </div>
          </div>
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
      {settings && platform === "macos" && (
        <section className="set-group">
          <div className="set-row">
            <div>
              <b>Hide apps already in front</b>
              <p>Press an app's key while that app is in front to hide it and go back to the app you used before.</p>
            </div>
            <Switch label="Hide apps already in front" checked={settings.toggleApps ?? true} onChange={(toggleApps) => change({ toggleApps })} />
          </div>
        </section>
      )}
      <section className="set-group">
        <div className="set-row">
          <div>
            <b>Save changes automatically</b>
            <p>Save Leader Cuts edits on their own, or turn this off to review and save them by hand.</p>
          </div>
          <Switch label="Save changes automatically" checked={autosave} onChange={setAutosave} />
        </div>
      </section>
      {settings?.motion === "lively" && reducedMotion() && <p className="msg warn">Your system asks for less motion, so the menu moves as Calm.</p>}
      {message && <p className="msg bad" role="alert"><FileText text={message} /></p>}
    </>
  );
}

/** A small drawing of each style for its picker button. */
function StylePicture({ style }: { style: MenuStyle }) {
  return (
    <svg viewBox="0 0 76 42" aria-hidden="true" fill="none" stroke="currentColor" strokeWidth="1.4">
      {style === "glassList" && (
        <>
          <rect x="20" y="3" width="36" height="36" rx="6" />
          <path d="M26 12h18M26 19h24M26 26h14M26 33h20" />
        </>
      )}
      {style === "keyGrid" && (
        <>
          <rect x="6" y="6" width="64" height="30" rx="6" />
          {[[13, 12], [25, 12], [43, 12], [19, 23], [37, 23], [55, 23]].map(([x, y]) => (
            <rect key={`${x}-${y}`} x={x} y={y} width="8" height="8" rx="2" />
          ))}
        </>
      )}
      {style === "dock" && (
        <>
          <rect x="3" y="13" width="70" height="16" rx="8" />
          {[10, 22, 34, 46, 58].map((x) => (
            <rect key={x} x={x} y="17" width="8" height="8" rx="2" />
          ))}
        </>
      )}
      {style === "ring" && (
        <>
          <circle cx="38" cy="21" r="19" />
          <circle cx="38" cy="21" r="6" />
          {[[38, 7], [50, 14], [50, 28], [38, 35], [26, 28], [26, 14]].map(([cx, cy]) => (
            <circle key={`${cx}-${cy}`} cx={cx} cy={cy} r="2.5" />
          ))}
        </>
      )}
    </svg>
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
