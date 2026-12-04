import { useContext, useState, useSyncExternalStore, type CSSProperties } from "react";
import { setMuted, type DeviceAudio } from "./api";
import { BatteryIcon, SpeakerIcon } from "./DeviceWidget";
import { batteryStatus, currentWeek } from "./format";
import { useDeviceReading, VolumeWritesContext } from "./useDeviceReading";

/** A week at a glance and the same battery and audio readings as the bar. */
export function DevicePanel() {
  const reading = useDeviceReading();
  if (!reading) return null;
  const { clock, battery, audio } = reading;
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
      {battery && <section className="bar-device-card" aria-label="Battery">
        <div className="bar-device-charge">
          <BatteryIcon percent={battery.percent} charging={battery.power.kind === "charging"} />
          <strong>{battery.percent}%</strong>
        </div>
        <p className="bar-device-card-note">{batteryStatus(battery)}</p>
      </section>}
      <VolumeCard key={audio?.outputId ?? "no-output"} audio={audio} />
    </div>
  );
}

function useVolumeWrites() {
  const writes = useContext(VolumeWritesContext);
  if (!writes) throw new Error("The Device panel needs the bar's volume controls.");
  return writes;
}

function VolumeCard({ audio }: { audio: DeviceAudio | null }) {
  const [muteFailure, setMuteFailure] = useState<string | null>(null);
  const writes = useVolumeWrites();
  const { draft, failure: volumeFailure } = useSyncExternalStore(writes.subscribe, writes.current);
  const failure = muteFailure ?? volumeFailure;
  const shown = audio?.volumeSettable && draft?.outputId === audio.outputId ? draft.percent : audio?.volume ?? null;
  const muted = audio?.muted === true;

  const changeVolume = (percent: number) => {
    if (!audio?.volumeSettable) return;
    setMuteFailure(null);
    void writes.change(audio.outputId, percent);
  };
  const changeMute = () => {
    if (!audio?.muteSettable) return;
    setMuteFailure(null);
    void setMuted(audio.outputId, !muted).catch((error: unknown) => setMuteFailure(String(error)));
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
