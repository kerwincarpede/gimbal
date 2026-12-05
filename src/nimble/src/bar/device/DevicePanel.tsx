import { useEffect, useLayoutEffect, useRef, useState, useSyncExternalStore, type CSSProperties } from "react";
import { keyLabel } from "../../app/keys";
import { audioOutputs, batteryHealth, batteryHistory, setAudioOutput, type DeviceAudio, type DeviceBattery, type DeviceBatteryHealth, type DeviceBatterySample, type DeviceOutputChoice } from "./api";
import { historyBars } from "./batteryHistory";
import { batteryPower } from "./batteryPower";
import { BatteryIcon, SpeakerIcon } from "./DeviceWidget";
import { CupIcon } from "./DisplayAwake";
import { awakeDuration, batteryStatus, currentWeek, monthCalendar, orderedChord } from "./format";
import { useDeviceReading, useDeviceReadings } from "./useDeviceReading";

/** The time, the full date and a month calendar with ISO week numbers. */
export function ClockPanel() {
  const reading = useDeviceReading();
  const [months, setMonths] = useState(0);
  if (!reading) return null;
  const { clock } = reading;
  if (!clock) {
    return <div className="bar-device-detail"><p className="bar-device-card-note">Clock unavailable</p></div>;
  }
  const week = currentWeek(clock);
  const month = monthCalendar(clock, months);
  return (
    <div className="bar-device-detail">
      <div className="bar-device-today">
        <time className="bar-device-time" dateTime={new Date(clock.minuteMs).toISOString()}>{clock.time}</time>
        <div className="bar-device-today-date"><strong>{week.weekday}</strong><span>{week.date}</span></div>
      </div>
      <section className="bar-device-month" aria-label="Calendar">
        <div className="bar-device-month-header">
          <button type="button" className="bar-slot" aria-label="Previous month" onClick={() => setMonths(months - 1)}>‹</button>
          <h3 key={month.title} className="bar-device-month-fade" aria-live="polite">{month.title}</h3>
          <button type="button" className="bar-slot bar-device-today-button" disabled={months === 0} onClick={() => setMonths(0)}>Today</button>
          <button type="button" className="bar-slot" aria-label="Next month" onClick={() => setMonths(months + 1)}>›</button>
        </div>
        {/* Remounting the grid crossfades the new month in, as the title does. */}
        <table key={month.title} className="bar-device-month-grid bar-device-month-fade">
          <thead>
            <tr>
              <th scope="col"><abbr title="ISO week">Wk</abbr></th>
              {month.weekdays.map((name) => <th key={name} scope="col">{name}</th>)}
            </tr>
          </thead>
          <tbody>
            {month.weeks.map(({ number, days }) => (
              <tr key={days[0].key}>
                <th scope="row" className="bar-device-week-number" aria-label={`Week ${number}`}>{number}</th>
                {days.map(({ key, day, label, inMonth, current }) => (
                  <td key={key} aria-label={label} aria-current={current ? "date" : undefined} data-outside={inMonth ? undefined : true}>{day}</td>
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

function BatteryDetails({ battery }: { battery: DeviceBattery }) {
  const health = useBatteryHealth();
  const onPower = battery.power.kind !== "discharging";
  const value = (text: string | null | undefined) => health === undefined ? "…" : text ?? "—";
  return (
    <dl className="bar-device-facts">
      <div><dt>Power source</dt><dd>{onPower ? "Power adapter" : "Battery"}</dd></div>
      <div><dt>Cycle count</dt><dd>{value(health?.cycleCount?.toLocaleString())}</dd></div>
      <div><dt>Maximum capacity</dt><dd>{value(health?.maxCapacity == null ? null : `${health.maxCapacity}%`)}</dd></div>
      <div><dt>Condition</dt><dd data-condition={health?.condition ?? undefined}>{value(health?.condition ? conditionLabel[health.condition] : null)}</dd></div>
    </dl>
  );
}

/** The charge, its state, its health and whether the display is kept awake. */
export function BatteryPanel() {
  const reading = useDeviceReading();
  if (!reading) return null;
  const { battery, displayAwake, clock } = reading;
  return (
    <div className="bar-device-detail">
      {battery ? <section className="bar-device-card bar-device-battery-card" aria-label="Battery" data-power={batteryPower(battery)}>
        <BatteryIcon percent={battery.percent} charging={battery.power.kind === "charging"} />
        <div className="bar-device-charge">
          <strong>{battery.percent}<span className="bar-device-unit">%</span></strong>
          <p className="bar-device-card-note">{batteryStatus(battery)}</p>
        </div>
        <span className="bar-device-chip">{powerChip[batteryPower(battery)]}</span>
        <div className="bar-device-gauge" aria-hidden="true"><i style={{ width: `${battery.percent}%` }} /></div>
      </section> : <p className="bar-device-card-note">No battery</p>}
      {battery && <BatteryHistory />}
      {battery && <BatteryDetails battery={battery} />}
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
  return (
    <div ref={root} className="bar-device-detail">
      <VolumeCard key={audio?.outputId ?? "no-output"} audio={audio} />
      <OutputPicker current={audio?.outputId ?? null} />
    </div>
  );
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
    <section className="bar-device-card bar-device-outputs" aria-label="Output devices">
      <ul role="list">
        {outputs.map(({ id, name }) => (
          <li key={id}>
            <button type="button" className="bar-slot bar-device-output" aria-pressed={id === current} onClick={() => choose(id)}>
              <SpeakerIcon muted={false} />
              <span>{name}</span>
              {id === current && <span className="bar-device-output-check" aria-hidden="true">✓</span>}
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
        <button className="bar-slot bar-device-mute" type="button" aria-label="Mute" aria-pressed={muted}
          title={muted ? "Unmute" : "Mute"} disabled={!audio?.muteSettable} onClick={changeMute}>
          <SpeakerIcon muted={muted} />
        </button>
        <input type="range" min={0} max={100} value={shown ?? 0} aria-label="Volume"
          aria-valuetext={shown === null ? "Unavailable" : `${shown}%`} disabled={!audio?.volumeSettable}
          style={{ "--p": `${shown ?? 0}%` } as CSSProperties}
          onChange={(event) => changeVolume(event.currentTarget.valueAsNumber)} />
        <strong>{shown === null ? "—" : `${shown}%`}</strong>
      </div>
      <p className="bar-device-card-note">{audio?.name ? `Output · ${audio.name}` : audio ? "Output name unavailable" : "No sound output"}</p>
      {failure && <p className="bar-device-error" role="alert">{failure}</p>}
    </section>
  );
}
