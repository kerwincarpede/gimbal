import { useEffect, useLayoutEffect, useRef, useState, useSyncExternalStore, type CSSProperties } from "react";
import { keyLabel } from "../../app/keys";
import { audioOutputs, batteryHealth, batteryHistory, setAudioOutput, type DeviceAudio,type DeviceBatteryHealth, type DeviceBatterySample, type DeviceOutputChoice } from "./api";
import { historyBars } from "./batteryHistory";
import { batteryPower } from "./batteryPower";
import { SpeakerIcon } from "./DeviceWidget";
import { CupIcon } from "./DisplayAwake";
import { awakeDuration, batteryStatus, monthCalendar, orderedChord, todayLabel, weekNumber } from "./format";
import { PanelHeader } from "../panels/PanelHeader";
import "./device-panel.css";
import { useDeviceReading, useDeviceReadings } from "./useDeviceReading";

/** The time and date large, then a Monday-first month with ISO week numbers. */
export function ClockPanel() {
  const reading = useDeviceReading();
  const [months, setMonths] = useState(0);
  if (!reading) return null;
  const { clock } = reading;
  if (!clock) {
    return <div className="bar-device-detail"><PanelHeader title="Clock" hidden /><p className="bar-device-card-note">Clock unavailable</p></div>;
  }
  const month = monthCalendar(clock, months);
  return (
    <div className="bar-device-detail">
      <PanelHeader title="Clock" hidden />
      <div className="bar-device-today">
        <time className="bar-device-time" dateTime={new Date(clock.minuteMs).toISOString()}>{clock.time}</time>
        <div className="bar-device-today-date"><strong>{todayLabel(clock)}</strong><span>Week {weekNumber(clock)}</span></div>
      </div>
      <section className="bar-device-month" aria-label="Calendar">
        <div className="bar-device-month-header">
          <h3 key={month.title} className="bar-device-month-fade" aria-live="polite">{month.title}</h3>
          <button type="button" className="bar-btn bar-device-today-button" disabled={months === 0} onClick={() => setMonths(0)}>Today</button>
          <button type="button" className="bar-btn bar-btn-square" aria-label="Previous month" onClick={() => setMonths(months - 1)}>
            <svg className="bar-glyph" viewBox="0 0 16 16" aria-hidden="true"><path d="M10 3.5 5.5 8l4.5 4.5" /></svg>
          </button>
          <button type="button" className="bar-btn bar-btn-square" aria-label="Next month" onClick={() => setMonths(months + 1)}>
            <svg className="bar-glyph" viewBox="0 0 16 16" aria-hidden="true"><path d="M6 3.5 10.5 8 6 12.5" /></svg>
          </button>
        </div>
        {/* Remounting the grid crossfades the new month in, as the title does. */}
        <table key={month.title} className="bar-device-month-grid bar-device-month-fade">
          <thead>
            <tr>
              <th scope="col"><abbr title="ISO week">Wk</abbr></th>
              {month.weekdays.map((name) => <th key={name} scope="col">{name.slice(0, 2)}</th>)}
            </tr>
          </thead>
          <tbody>
            {month.weeks.map(({ number, days }) => (
              <tr key={days[0].key}>
                <th scope="row" className="bar-device-week-number" aria-label={`Week ${number}`}>{number}</th>
                {days.map(({ key, day, label, inMonth, current }) => (
                  <td key={key} aria-label={label} aria-current={current ? "date" : undefined} data-outside={inMonth ? undefined : true}><span>{day}</span></td>
                ))}
              </tr>
            ))}
          </tbody>
        </table>
      </section>
    </div>
  );
}

const conditionLabel = { normal: "Normal", serviceRecommended: "Service recommended" } as const;

/** Reads the battery's wear once each time the panel opens. */
function useBatteryHealth() {
  const [health, setHealth] = useState<DeviceBatteryHealth | null | undefined>(undefined);
  useEffect(() => {
    let current = true;
    batteryHealth().then((next) => { if (current) setHealth(next); }, () => { if (current) setHealth(null); });
    return () => { current = false; };
  }, []);
  return health;
}

/** Reads the last 12 hours of charge each time the panel opens. */
function useBatteryHistory() {
  const [samples, setSamples] = useState<DeviceBatterySample[]>([]);
  useEffect(() => {
    let current = true;
    batteryHistory().then((next) => { if (current) setSamples(next); }, () => {});
    return () => { current = false; };
  }, []);
  return samples;
}

/** The last 12 hours as half-hour bars: charging, on battery, or low. */
function BatteryHistory() {
  const samples = useBatteryHistory();
  if (!samples.length) return null;
  const bars = historyBars(samples, samples[samples.length - 1].at);
  return (
    <figure className="bar-device-history" aria-label="Charge over the last 12 hours">
      <div className="bar-device-history-head">
        <span>Last 12 hours</span>
        <span className="bar-device-history-key"><span data-state="charging">Charging</span><span data-state="battery">On battery</span></span>
      </div>
      <div className="bar-device-history-bars" aria-hidden="true">
        {bars.map((bar, index) => (
          <i key={index} data-state={bar.state} style={{ "--h": `${bar.percent ?? 0}%`, "--i": index } as CSSProperties} />
        ))}
      </div>
      <figcaption><span>12 h ago</span><span>6 h</span><span>Now</span></figcaption>
    </figure>
  );
}

const powerChip = { low: "Low battery", charging: "Charging", full: "On power", battery: "On battery" } as const;

function BatteryDetails() {
  const health = useBatteryHealth();
  const capacity = health?.maxCapacity;
  // A fact the Mac does not report is left out rather than shown as a dash.
  const facts: { name: string; value: string | null; extra?: React.ReactNode; condition?: string }[] = [
    {
      name: "Maximum capacity",
      value: capacity == null ? null : `${capacity}%`,
      extra: capacity == null ? null : <span className="bar-device-mini" aria-hidden="true"><i style={{ width: `${capacity}%` }} /></span>,
    },
    { name: "Cycle count", value: health?.cycleCount == null ? null : health.cycleCount.toLocaleString() },
    {
      name: "Condition",
      value: health?.condition ? conditionLabel[health.condition] : null,
      condition: health?.condition ?? undefined,
    },
    { name: "Temperature", value: health?.temperature == null ? null : `${health.temperature} °C` },
  ];
  const shown = health === undefined ? [] : facts.filter((fact) => fact.value !== null);
  if (shown.length === 0) return null;
  return (
    <dl className="bar-device-facts">
      {shown.map(({ name, value, extra, condition }) => (
        <div key={name}>
          <dt>{name}</dt>
          <dd data-condition={condition}>{value}{extra}</dd>
        </div>
      ))}
    </dl>
  );
}

/** The charge, its state, its health and whether the display is kept awake. */
export function BatteryPanel() {
  const reading = useDeviceReading();
  if (!reading) return null;
  const { battery, displayAwake, clock } = reading;
  const power = battery ? batteryPower(battery) : null;
  const chip = battery?.power.kind === "charged" ? "Fully charged" : power ? powerChip[power] : null;
  return (
    <div className="bar-device-detail">
      <PanelHeader title="Battery" subtitle={battery ? (battery.power.kind === "discharging" ? "Battery" : "Power adapter") : undefined}>
        {chip && <span className="bar-chip bar-device-chip" data-power={power}>{chip}</span>}
      </PanelHeader>
      {battery ? <section className="bar-device-battery-card" aria-label="Battery" data-power={power}>
        <div className="bar-hero">
          <strong>{battery.percent}<small className="bar-device-unit">%</small></strong>
          <span>{batteryStatus(battery)}</span>
        </div>
        <div className="bar-device-gauge" aria-hidden="true"><i style={{ width: `${battery.percent}%` }} /></div>
      </section> : <p className="bar-device-card-note">No battery</p>}
      {battery && <BatteryHistory />}
      {battery && <BatteryDetails />}
      {displayAwake && <div className="bar-device-awake">
        <CupIcon />
        <p className="bar-device-card-note">
          Keeping the display awake{clock && ` for ${awakeDuration(displayAwake.sinceMs, clock.minuteMs)}`}
        </p>
        {displayAwake.stopChord && <p className="bar-device-card-note bar-device-awake-stop">
          <kbd className="kc xs">{keyLabel(orderedChord(displayAwake.stopChord), "macos")}</kbd> stops
        </p>}
      </div>}
    </div>
  );
}

/** The current output, its volume and mute, and the other outputs to switch to. */
export function VolumePanel() {
  const audio = useDeviceReading()?.audio ?? null;
  const root = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    root.current?.querySelector<HTMLInputElement>("input[type=range]")?.focus({ preventScroll: true });
  }, []);
  const subtitle = audio?.name ? audio.name : audio ? "Output name unavailable" : "No sound output";
  return (
    <div ref={root} className="bar-device-detail">
      <PanelHeader title="Sound" subtitle={subtitle} />
      <VolumeCard key={audio?.outputId ?? "no-output"} audio={audio} />
      <OutputPicker current={audio?.outputId ?? null} />
    </div>
  );
}

/** A circular glyph for an output, from its name. */
function OutputGlyph({ name }: { name: string }) {
  const path = /airpods|headphone|buds|beats|headset/i.test(name)
    ? "M5 3a2.2 2.2 0 0 0-2.2 2.2c0 1.6 1.4 2.4 2.2 2.4v5.4M11 3a2.2 2.2 0 0 1 2.2 2.2c0 1.6-1.4 2.4-2.2 2.4v5.4"
    : /display|hdmi|tv|monitor|hisense|lg |dell/i.test(name)
      ? "M1.8 2.6h12.4v8.4H1.8zM6 13.6h4M8 11v2.6"
      : /macbook|built-in|speakers/i.test(name)
        ? "M3 3.5h10v7H3zM1.5 12.5h13"
        : "M2 6h2.5L8 3v10L4.5 10H2zM10.3 6a3 3 0 0 1 0 4";
  return <svg className="bar-glyph" viewBox="0 0 16 16" aria-hidden="true"><path d={path} /></svg>;
}

function OutputPicker({ current }: { current: number | null }) {
  const [outputs, setOutputs] = useState<DeviceOutputChoice[] | null>(null);
  const [failure, setFailure] = useState<string | null>(null);
  useEffect(() => {
    let live = true;
    audioOutputs().then((next) => { if (live) setOutputs(next); }, () => { if (live) setOutputs([]); });
    return () => { live = false; };
  }, []);
  if (!outputs || outputs.length < 2) return null;
  const choose = (id: number) => {
    if (id === current) return;
    setFailure(null);
    setAudioOutput(id).catch((error: unknown) => setFailure(String(error)));
  };
  return (
    <section className="bar-device-outputs" aria-label="Output devices">
      <span className="bar-panel-caps">Output</span>
      <ul role="list">
        {outputs.map(({ id, name }) => (
          <li key={id}>
            <button type="button" className="bar-device-output" aria-pressed={id === current} onClick={() => choose(id)}>
              <span className="bar-device-output-icon"><OutputGlyph name={name} /></span>
              <span className="bar-device-output-name">{name}</span>
              <svg className="bar-glyph bar-device-output-check" viewBox="0 0 16 16" aria-hidden="true"><path d="M3.5 8.4 6.6 11.4 12.6 4.8" /></svg>
            </button>
          </li>
        ))}
      </ul>
      {failure && <p className="bar-device-error" role="alert">{failure}</p>}
    </section>
  );
}

function VolumeCard({ audio }: { audio: DeviceAudio | null }) {
  const readings = useDeviceReadings();
  const volume = useSyncExternalStore(readings.volume.subscribe, readings.volume.current);
  const mute = useSyncExternalStore(readings.mute.subscribe, readings.mute.current);
  const failure = mute.failure ?? volume.failure;
  const shown = audio?.volumeSettable && volume.draft?.outputId === audio.outputId ? volume.draft.value : audio?.volume ?? null;
  const muted = audio?.muteSettable && mute.draft?.outputId === audio.outputId ? mute.draft.value : audio?.muted === true;

  const changeVolume = (percent: number) => {
    if (audio) readings.changeVolume(audio.outputId, percent);
  };
  const changeMute = () => {
    if (audio) readings.toggleMute(audio.outputId);
  };

  return (
    <section className="bar-device-card" aria-label="Sound output">
      <div className="bar-device-volume-row">
        <button className="bar-btn bar-btn-square bar-device-mute" type="button" aria-label="Mute" data-muted={muted || undefined}
          aria-pressed={muted} title={muted ? "Unmute" : "Mute"} disabled={!audio?.muteSettable} onClick={changeMute}>
          <SpeakerIcon muted={muted} />
        </button>
        <input type="range" min={0} max={100} value={shown ?? 0} aria-label="Volume" data-muted={muted || undefined}
          aria-valuetext={shown === null ? "Unavailable" : `${shown}%`} disabled={!audio?.volumeSettable}
          style={{ "--p": `${shown ?? 0}%` } as CSSProperties}
          onChange={(event) => changeVolume(event.currentTarget.valueAsNumber)} />
        <strong>{shown === null ? "—" : `${shown}%`}</strong>
      </div>
      {failure && <p className="bar-device-error" role="alert">{failure}</p>}
    </section>
  );
}
