import { seconds } from "./format";
import { tabIds } from "./tabs";
import { useLayoutEffect, useRef, useState, type CSSProperties, type KeyboardEvent, type ReactNode } from "react";

export interface SegmentOption<T extends string> {
  value: T;
  label: ReactNode;
  /** Why the option cannot be chosen; disables it. */
  disabled?: string;
}

interface SegmentedProps<T extends string> {
  label: string;
  options: SegmentOption<T>[];
  value: T;
  onChange: (value: T) => void;
  size?: "sm";
  full?: boolean;
  /**
   * `nav` marks the current page instead of a checked radio. `tablist` makes
   * each option a tab that shows the panel `tabIds(id, value)` names, and the
   * arrow keys move between them.
   */
  role?: "radiogroup" | "nav" | "tablist";
  /** With `tablist`: the prefix of each tab's and panel's id. */
  id?: string;
}


/** A segmented control whose thumb slides into its detent. */
export function Segmented<T extends string>({ label, options, value, onChange, size, full, role = "radiogroup", id = "seg" }: SegmentedProps<T>) {
  const root = useRef<HTMLDivElement>(null);
  const [thumb, setThumb] = useState<{ width: number; left: number } | null>(null);
  const [ready, setReady] = useState(false);

  useLayoutEffect(() => {
    const place = () => {
      const on = root.current?.querySelector<HTMLButtonElement>(`button[data-value="${CSS.escape(value)}"]`);
      setThumb(on && on.offsetWidth ? { width: on.offsetWidth, left: on.offsetLeft } : null);
    };
    place();
    const frame = requestAnimationFrame(() => setReady(true));
    const observer = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(place);
    if (root.current) observer?.observe(root.current);
    return () => {
      cancelAnimationFrame(frame);
      observer?.disconnect();
    };
  }, [value, options.length]);

  const className = ["seg", size, full ? "full" : "", ready ? "ready" : ""].filter(Boolean).join(" ");
  const buttons = options.map((option) => {
    const on = option.value === value;
    const ids = tabIds(id, option.value);
    const state = role === "nav"
      ? { "aria-current": on ? ("page" as const) : undefined }
      : role === "tablist"
        ? { role: "tab", id: ids.tab, "aria-selected": on, "aria-controls": ids.panel, tabIndex: on ? 0 : -1 }
        : { role: "radio", "aria-checked": on };
    return (
      <button
        key={option.value}
        type="button"
        data-value={option.value}
        disabled={!!option.disabled}
        title={option.disabled}
        onClick={() => onChange(option.value)}
        {...state}
      >
        {option.label}
      </button>
    );
  });
  const thumbEl = (
    <span className="seg-thumb" aria-hidden="true" style={thumb ? { width: thumb.width, transform: `translateX(${thumb.left - 3}px)` } : undefined} />
  );
  // Tabs take one stop in the tab order; the arrow keys choose the next one.
  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    const step = event.key === "ArrowRight" ? 1 : event.key === "ArrowLeft" ? -1 : 0;
    if (!step) return;
    const usable = options.filter((option) => !option.disabled);
    const at = usable.findIndex((option) => option.value === value);
    const next = usable[(at + step + usable.length) % usable.length];
    event.preventDefault();
    onChange(next.value);
    root.current?.querySelector<HTMLButtonElement>(`button[data-value="${CSS.escape(next.value)}"]`)?.focus();
  };
  if (role === "tablist") {
    return (
      <div ref={root} className={className} role="tablist" aria-label={label} onKeyDown={onKeyDown}>
        {thumbEl}
        {buttons}
      </div>
    );
  }
  return role === "nav" ? (
    <nav ref={root} className={className} aria-label={label}>
      {thumbEl}
      {buttons}
    </nav>
  ) : (
    <div ref={root} className={className} role="radiogroup" aria-label={label}>
      {thumbEl}
      {buttons}
    </div>
  );
}

/** A hardware switch. */
export function Switch({ label, checked, onChange, disabled, describedBy }: {
  label: string;
  checked: boolean;
  onChange: (next: boolean) => void;
  disabled?: boolean;
  describedBy?: string;
}) {
  return <button type="button" role="switch" className="sw" aria-label={label} aria-checked={checked}
    aria-describedby={describedBy} disabled={disabled} onClick={() => onChange(!checked)} />;
}

interface FaderProps {
  label: string;
  /** Milliseconds. */
  min: number;
  max: number;
  step: number;
  value: number;
  /** Tick spacing and major tick spacing, in milliseconds. */
  tick: number;
  major: number;
  disabled?: boolean;
  onChange: (value: number) => void;
}

/** A slider with tick marks and a seconds readout. No millisecond fields anywhere. */
export function Fader({ label, min, max, step, value, tick, major, disabled, onChange }: FaderProps) {
  const ticks = Array.from({ length: Math.round((max - min) / tick) + 1 }, (_, i) => min + i * tick);
  const percent = ((value - min) / (max - min)) * 100;
  return (
    <div className="fader">
      <div className="fader-track">
        <input
          type="range"
          aria-label={label}
          aria-valuetext={seconds(value)}
          min={min}
          max={max}
          step={step}
          value={value}
          disabled={disabled}
          style={{ "--p": `${percent}%` } as CSSProperties}
          onChange={(event) => onChange(Number(event.target.value))}
        />
        <div className="ticks" aria-hidden="true">
          {ticks.map((at) => <span key={at} className={at % major === 0 ? "maj" : undefined} />)}
        </div>
        <div className="scale" aria-hidden="true">
          <span>{seconds(min)}</span>
          <span>{seconds(max)}</span>
        </div>
      </div>
      <output className="readout">{seconds(value)}</output>
    </div>
  );
}
