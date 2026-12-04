import { useLayoutEffect, useRef, useState, useSyncExternalStore, type CSSProperties } from "react";
import { keyLabel } from "../../app/keys";
import type { DeviceAudio } from "./api";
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
          <h3 key={month.title} aria-live="polite">{month.title}</h3>
          <button type="button" className="bar-slot" aria-label="Next month" onClick={() => setMonths(months + 1)}>›</button>
        </div>
        <table className="bar-device-month-grid">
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

/** The charge, its state and whether the display is kept awake. */
export function BatteryPanel() {
  const reading = useDeviceReading();
  if (!reading) return null;
  const { battery, displayAwake, clock } = reading;
  return (
    <div className="bar-device-detail">
      {battery ? <section className="bar-device-card bar-device-battery-card" aria-label="Battery">
        <BatteryIcon percent={battery.percent} charging={battery.power.kind === "charging"} />
        <div className="bar-device-charge">
          <strong>{battery.percent}%</strong>
          <p className="bar-device-card-note">{batteryStatus(battery)}</p>
        </div>
      </section> : <p className="bar-device-card-note">No battery</p>}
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

/** The current output, its volume and mute. */
export function VolumePanel() {
  const audio = useDeviceReading()?.audio ?? null;
  const root = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    root.current?.querySelector<HTMLInputElement>("input[type=range]")?.focus({ preventScroll: true });
  }, []);
  return (
    <div ref={root} className="bar-device-detail">
      <VolumeCard key={audio?.outputId ?? "no-output"} audio={audio} />
    </div>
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
