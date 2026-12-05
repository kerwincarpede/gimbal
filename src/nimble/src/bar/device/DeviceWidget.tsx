import type { DeviceBattery } from "./api";
import { batteryStatus, clockDate } from "./format";
import { useDeviceReading } from "./useDeviceReading";
import "./device.css";

export type DeviceWidgetId = "battery" | "volume" | "clock";

/** At or below this charge, on battery, the reading turns red. */
export const LOW_BATTERY = 20;

/** The battery's state as the bar draws it: `low`, `charging`, `full` on power, or `battery`. */
export function batteryPower(battery: DeviceBattery): "low" | "charging" | "full" | "battery" {
  const { kind } = battery.power;
  if (kind === "charging") return "charging";
  if (kind === "charged" || kind === "pluggedIn") return "full";
  return battery.percent <= LOW_BATTERY ? "low" : "battery";
}

export function BatteryIcon({ percent, charging }: { percent: number; charging: boolean }) {
  return (
    <svg className="bar-device-icon bar-battery-icon" viewBox="0 0 24 16" aria-hidden="true">
      <rect x="1" y="3" width="20" height="10" rx="2.5" fill="none" stroke="currentColor" />
      <path d="M23 6v4" stroke="currentColor" strokeLinecap="round" />
      <rect className="bar-battery-level" x="3" y="5" width={16 * Math.max(percent, 6) / 100} height="6" rx="1" fill="currentColor" opacity={charging ? 0.45 : 1} />
      {charging && <path d="M12 4 8.5 8.7H11L10 12l3.5-4.7H11z" fill="currentColor" />}
    </svg>
  );
}

export function SpeakerIcon({ muted }: { muted: boolean }) {
  return (
    <svg className="bar-device-icon bar-speaker-icon" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="M2 6h2.5L8 3v10L4.5 10H2z" />
      {muted ? <path d="m10.5 6 4 4m0-4-4 4" /> : <path d="M10.3 6a3 3 0 0 1 0 4M12.3 4a5.7 5.7 0 0 1 0 8" />}
    </svg>
  );
}

/** One of the Device panel's three entry points. */
export function DeviceWidget({ kind, showDate, expanded, onOpen }: {
  kind: DeviceWidgetId;
  showDate: boolean;
  expanded: boolean;
  onOpen: (trigger: HTMLButtonElement) => void;
}) {
  const reading = useDeviceReading();
  if (!reading) return null;
  const { clock, battery, audio } = reading;
  let title: string;
  let content: React.ReactNode;
  let power: string | undefined;
  switch (kind) {
    case "clock": {
      if (!clock) return null;
      const date = clockDate(clock);
      title = `Clock: ${clock.time}, ${date}`;
      content = <>{showDate && <span className="bar-device-date">{date}</span>}<span>{clock.time}</span></>;
      break;
    }
    case "battery": {
      if (!battery) return null;
      title = `Battery: ${battery.percent}%. ${batteryStatus(battery)}`;
      power = batteryPower(battery);
      content = <><BatteryIcon percent={battery.percent} charging={battery.power.kind === "charging"} /><span>{battery.percent}<span className="bar-device-unit">%</span></span></>;
      break;
    }
    case "volume": {
      const volume = audio?.volume;
      title = `${volume == null ? "Volume unavailable" : `Volume: ${volume}%`}${audio?.muted ? ", muted" : ""}`;
      content = <><SpeakerIcon muted={audio?.muted === true} /><span>{volume == null ? "—" : <>{volume}<span className="bar-device-unit">%</span></>}</span></>;
      break;
    }
  }
  return (
    <button type="button" className={`bar-slot bar-device-widget bar-device-${kind}`} aria-label={title} title={title}
      aria-haspopup="dialog" aria-expanded={expanded} data-power={power} data-panel-trigger onClick={(event) => onOpen(event.currentTarget)}>
      {content}
    </button>
  );
}
