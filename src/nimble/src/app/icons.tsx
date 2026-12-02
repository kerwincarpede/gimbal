/** The 16 px line icons the window uses, drawn with the current colour. */
const PATHS = {
  app: <><rect x="2" y="3" width="12" height="10" rx="2" /><path d="M2 6h12" /></>,
  folder: <path d="M2 4.5A1.5 1.5 0 0 1 3.5 3h3l1.5 1.5h4.5A1.5 1.5 0 0 1 14 6v5.5a1.5 1.5 0 0 1-1.5 1.5h-9A1.5 1.5 0 0 1 2 11.5z" />,
  url: <><circle cx="8" cy="8" r="6" /><path d="M2 8h12M8 2c2.2 2.2 2.2 9.8 0 12M8 2c-2.2 2.2-2.2 9.8 0 12" /></>,
  cmd: <><rect x="2" y="3" width="12" height="10" rx="2" /><path d="M5 7l2 1.5L5 10M8.5 10.5H11" /></>,
  launch: <path d="M5 3.5v9l7-4.5z" />,
  rearrange: <><rect x="2" y="3" width="12" height="10" rx="1.5" /><path d="M8 3v10M8 8h6" /></>,
  menu: <path d="M3 4.5h10M3 8h10M3 11.5h6" />,
  shield: <><path d="M8 1.8l5 2v4c0 3-2.2 5.2-5 6.4C5.2 13 3 10.8 3 7.8v-4z" /><path d="M5.8 8l1.6 1.6 3-3" /></>,
  x: <path d="M4 4l8 8M12 4l-8 8" />,
  check: <path d="M3.5 8.5l3 3 6-7" />,
  chev: <path d="M6 3.5L10.5 8 6 12.5" />,
  back: <path d="M10 3.5L5.5 8 10 12.5" />,
  more: <><circle cx="3.5" cy="8" r=".8" /><circle cx="8" cy="8" r=".8" /><circle cx="12.5" cy="8" r=".8" /></>,
  plus: <path d="M8 3v10M3 8h10" />,
  search: <><circle cx="7" cy="7" r="4.5" /><path d="M10.5 10.5L14 14" /></>,
  warn: <><path d="M8 2.5l6 10.5H2z" /><path d="M8 7v2.5M8 11.4v.1" /></>,
  info: <><circle cx="8" cy="8" r="6" /><path d="M8 7.2v4M8 5v.1" /></>,
  edit: <path d="M10.5 2.5l3 3L6 13H3v-3z" />,
  copy: <><rect x="5" y="5" width="8.5" height="8.5" rx="1.5" /><path d="M3 10.5V4a1.5 1.5 0 0 1 1.5-1.5H10" /></>,
  trash: <path d="M3 4.5h10M6.5 4.5V3h3v1.5M4.5 4.5l.7 8.5h5.6l.7-8.5" />,
  cut: <><circle cx="4.5" cy="11.5" r="2" /><circle cx="11.5" cy="11.5" r="2" /><path d="M5.9 10 12 2.5M10.1 10 4 2.5" /></>,
  paste: <><rect x="3.5" y="3.5" width="9" height="10.5" rx="1.5" /><path d="M6 3.5V2.5h4v1M6 7.5h4M6 10h3" /></>,
  play: <path d="M5 3.2v9.6l7.4-4.8z" fill="currentColor" />,
  gear: <><path d="M6.55 3.53L6.88 1.8h2.24l.33 1.73 1.69.98 1.67-.58 1.12 1.94-1.33 1.15v1.96l1.33 1.15-1.12 1.94-1.67-.58-1.69.98-.33 1.73H6.88l-.33-1.73-1.69-.98-1.67.58-1.12-1.94 1.33-1.15V7.02L2.07 5.87l1.12-1.94 1.67.58z" /><circle cx="8" cy="8" r="1.9" /></>,
  sun: <><circle cx="8" cy="8" r="2.8" /><path d="M8 1.5v1.4M8 13.1v1.4M1.5 8h1.4M13.1 8h1.4M3.4 3.4l1 1M11.6 11.6l1 1M3.4 12.6l1-1M11.6 4.4l1-1" /></>,
  moon: <path d="M13.2 10A5.6 5.6 0 0 1 6 2.8a5.6 5.6 0 1 0 7.2 7.2z" />,
  auto: <><circle cx="8" cy="8" r="5.8" /><path d="M8 2.2a5.8 5.8 0 0 1 0 11.6z" fill="currentColor" /></>,
  palette: <><path d="M8 2a6 6 0 1 0 0 12c1 0 1.4-.7 1.1-1.5-.4-1 .2-2 1.3-2h1.4A2.2 2.2 0 0 0 14 8.3 6.2 6.2 0 0 0 8 2z" /><circle cx="5" cy="7.5" r=".95" fill="currentColor" stroke="none" /><circle cx="7.3" cy="4.9" r=".95" fill="currentColor" stroke="none" /><circle cx="10.5" cy="5.4" r=".95" fill="currentColor" stroke="none" /></>,
  lock: <><rect x="3" y="7" width="10" height="7" rx="1.5" /><path d="M5.5 7V5a2.5 2.5 0 0 1 5 0v2" /></>,
  config: <><path d="M2 4.5A1.5 1.5 0 0 1 3.5 3h3l1.5 1.5h4.5A1.5 1.5 0 0 1 14 6v5.5a1.5 1.5 0 0 1-1.5 1.5h-9A1.5 1.5 0 0 1 2 11.5z" /><path d="M6 9.5h4" /></>,
  update: <path d="M13 8a5 5 0 1 1-1.5-3.6M13 2.5v2.5h-2.5" />,
  capture: <><path d="M2 5V3.5A1.5 1.5 0 0 1 3.5 2H5M11 2h1.5A1.5 1.5 0 0 1 14 3.5V5M14 11v1.5a1.5 1.5 0 0 1-1.5 1.5H11M5 14H3.5A1.5 1.5 0 0 1 2 12.5V11" /><rect x="5" y="5" width="6" height="6" rx="1" /></>,
  blank: <><rect x="3" y="2" width="10" height="12" rx="1.5" /><path d="M8 6v4M6 8h4" /></>,
  history: <><circle cx="8" cy="8" r="6" /><path d="M8 4.5V8l2.3 1.5" /></>,
  key: <><rect x="1.5" y="4" width="13" height="8" rx="1.5" /><path d="M4 6.6h.1M6.5 6.6h.1M9 6.6h.1M11.5 6.6h.1M4.5 9.5h7" /></>,
  display: <><rect x="1.8" y="2.5" width="12.4" height="8.5" rx="1.2" /><path d="M6 14h4M8 11v3" /></>,
  power: <path d="M8 2v5M4.6 4.2a5 5 0 1 0 6.8 0" />,
  bulb: <><path d="M5.5 10.5a4 4 0 1 1 5 0V12h-5z" /><path d="M6 14h4" /></>,
  bench: <><path d="M8 2.2l6 3.3L8 8.8 2 5.5z" /><path d="M2 8.8L8 12.1l6-3.3" /></>,
  exclude: <><circle cx="8" cy="8" r="5.5" /><path d="M4.2 4.2l7.6 7.6" /></>,
  float: <><rect x="2" y="2.7" width="8" height="6.6" rx="1" strokeDasharray="1.7 1.7" /><rect x="6" y="6.7" width="8" height="6.6" rx="1" /></>,
  tiles: <><rect x="2" y="3" width="5.5" height="10" rx="1" /><rect x="8.5" y="3" width="5.5" height="4.5" rx="1" /><rect x="8.5" y="8.5" width="5.5" height="4.5" rx="1" /></>,
} as const;

export type IconName = keyof typeof PATHS;

/** A decorative line icon; the control around it carries the label. */
export function Icon({ name, className = "" }: { name: IconName; className?: string }) {
  return (
    <svg className={`i ${className}`.trim()} viewBox="0 0 16 16" aria-hidden="true">
      {PATHS[name]}
    </svg>
  );
}

/** The six-dot drag handle. */
export function Grip() {
  return (
    <svg className="i fill" viewBox="0 0 16 16" aria-hidden="true">
      <circle cx="6" cy="4" r="1.1" />
      <circle cx="10" cy="4" r="1.1" />
      <circle cx="6" cy="8" r="1.1" />
      <circle cx="10" cy="8" r="1.1" />
      <circle cx="6" cy="12" r="1.1" />
      <circle cx="10" cy="12" r="1.1" />
    </svg>
  );
}
