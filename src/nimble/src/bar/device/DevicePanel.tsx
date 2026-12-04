import { useEffect, useRef, useState, type CSSProperties } from "react";
import { setMuted, setVolume, type DeviceAudio } from "./api";
import { BatteryIcon, SpeakerIcon } from "./DeviceWidget";
import { batteryStatus, currentWeek } from "./format";
import { useDeviceReading } from "./useDeviceReading";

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

function VolumeCard({ audio }: { audio: DeviceAudio | null }) {
  const [failure, setFailure] = useState<string | null>(null);
  const [draft, setDraft] = useState<{ percent: number; written: boolean } | null>(null);
  const next = useRef<number | null>(null);
  const writing = useRef(false);
  const pending = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const disposed = useRef(false);
  useEffect(() => {
    disposed.current = false;
    return () => {
      disposed.current = true;
      next.current = null;
      clearTimeout(pending.current);
    };
  }, []);
  const volume = audio?.volume ?? null;
  if (draft?.written && draft.percent === volume) setDraft(null);
  const shown = audio?.volumeSettable ? draft?.percent ?? volume : volume;
  const muted = audio?.muted === true;

  // Keep the thumb under the pointer while the system replies. Coalesce fast
  // drag events so only one native write is outstanding at a time.
  const changeVolume = async (percent: number) => {
    if (!audio?.volumeSettable) return;
    clearTimeout(pending.current);
    next.current = percent;
    setDraft({ percent, written: false });
    if (writing.current) return;
    writing.current = true;
    setFailure(null);
    try {
      while (next.current !== null) {
        const requested = next.current;
        next.current = null;
        await setVolume(audio.outputId, requested);
      }
      if (!disposed.current) {
        // CoreAudio can acknowledge an async write before its listener fires.
        // Fall back to its last reading if the device quantises this value or
        // never publishes a result; this one-shot timeout does not sample.
        setDraft((value) => value && { ...value, written: true });
        pending.current = setTimeout(() => setDraft(null), 750);
      }
    } catch (error) {
      next.current = null;
      if (!disposed.current) {
        setDraft(null);
        setFailure(String(error));
      }
    } finally {
      writing.current = false;
    }
  };
  const changeMute = () => {
    if (!audio?.muteSettable) return;
    setFailure(null);
    void setMuted(audio.outputId, !muted).catch((error: unknown) => setFailure(String(error)));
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
          onChange={(event) => void changeVolume(event.currentTarget.valueAsNumber)} />
        <strong>{shown === null ? "—" : `${shown}%`}</strong>
      </div>
      <p className="bar-device-card-note">{audio?.name ? `Output · ${audio.name}` : audio ? "Output name unavailable" : "No sound output"}</p>
      {failure && <p className="bar-device-error" role="alert">{failure}</p>}
    </section>
  );
}
