import { useSyncExternalStore, type CSSProperties } from "react";
import { keyLabel } from "../../app/keys";
import type { DeviceAudio } from "./api";
import { BatteryIcon, SpeakerIcon } from "./DeviceWidget";
import { CupIcon } from "./DisplayAwake";
import { awakeDuration, batteryStatus, currentWeek, orderedChord } from "./format";
import { useDeviceReading, useDeviceReadings } from "./useDeviceReading";

/** A week at a glance and the same battery and audio readings as the bar. */
export function DevicePanel() {
  const reading = useDeviceReading();
  if (!reading) return null;
  const { clock, battery, audio, displayAwake } = reading;
  const week = clock && currentWeek(clock);
  return (
    <div className="bar-device-detail">
      {clock && week && <>
        <div className="bar-device-today">
          <time className="bar-device-time" dateTime={new Date(clock.minuteMs).toISOString()}>{clock.time}</time>
          <div className="bar-device-today-date"><strong>{week.weekday}</strong><span>{week.date}</span></div>
        </div>
        <div className="bar-device-week" role="group" aria-label="This week">
          {week.days.map(({ key, name, day, label, current }) => (
            <time key={key} aria-label={label} aria-current={current ? "date" : undefined}>
              <span>{name}</span><strong>{day}</strong>
            </time>
          ))}
        </div>
      </>}
      {battery && <section className="bar-device-card bar-device-battery-card" aria-label="Battery">
        <BatteryIcon percent={battery.percent} charging={battery.power.kind === "charging"} />
        <div className="bar-device-charge">
          <strong>{battery.percent}%</strong>
          <p className="bar-device-card-note">{batteryStatus(battery)}</p>
        </div>
      </section>}
      <VolumeCard key={audio?.outputId ?? "no-output"} audio={audio} />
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
