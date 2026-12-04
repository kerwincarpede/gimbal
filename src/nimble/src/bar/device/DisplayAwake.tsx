import { useDeviceReading } from "./useDeviceReading";
import "./device.css";

/** The amber cup that marks an active display-sleep assertion. */
export function CupIcon() {
  return (
    <svg className="bar-device-icon" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="M2.5 6h9v3a4.5 4.5 0 0 1-9 0V6Zm9 1h1.3a1.7 1.7 0 0 1 0 3.4h-1.5M2 14.5h10M5.5 2v2M8.5 1.5V4" />
    </svg>
  );
}

/** A stop button, not a switch: it only exists while display awake is on. */
export function DisplayAwakeCup({ onStop }: { onStop: () => void }) {
  const reading = useDeviceReading();
  if (!reading?.displayAwake) return null;
  return (
    <button type="button" className="bar-slot bar-device-cup" aria-label="Let the display sleep"
      title="Display is kept awake. Click to let it sleep." onClick={onStop}>
      <CupIcon />
    </button>
  );
}
