import { createContext, useContext, type MouseEventHandler, type ReactNode } from "react";
import { SystemPanelReading, useSystemReading } from "./useSystemReading";
import "./system.css";

const CpuPercent = createContext<number | null>(null);
const MemoryPercent = createContext<number | null>(null);

const digits = "0123456789 ";
const glyphRows = (glyphs: string) => Array.from(glyphs, (glyph) => <span key={glyph}>{glyph}</span>);
const digitRows = glyphRows(digits);
const suffixRows = glyphRows("%—");

function GlyphStrip({ rows, row }: { rows: ReactNode; row: number }) {
  return (
    <span className="bar-system-glyph-clip">
      <span className="bar-system-glyph-strip" style={{ transform: `translate3d(0, ${-row}em, 0)` }}>
        {rows}
      </span>
    </span>
  );
}

/** Reuses painted tabular glyphs instead of asking WebKit to repaint changed text. */
function PercentGlyphs({ percent }: { percent: number | null }) {
  const paddedDigits = (percent === null ? "" : String(percent)).padStart(3, " ");
  return (
    <span className="bar-system-value" aria-hidden="true">
      {Array.from(paddedDigits, (digit, place) => <GlyphStrip key={place} rows={digitRows} row={digits.indexOf(digit)} />)}
      <GlyphStrip rows={suffixRows} row={percent === null ? 1 : 0} />
    </span>
  );
}

/** Shares one subscription without re-rendering the Workspace controls on each reading. */
export function SystemReadings({ children }: { children: ReactNode }) {
  const reading = useSystemReading();
  return (
    <CpuPercent value={reading?.cpuPercent ?? null}>
      <MemoryPercent value={reading?.memory?.usedPercent ?? null}>
        <SystemPanelReading value={reading}>{children}</SystemPanelReading>
      </MemoryPercent>
    </CpuPercent>
  );
}

/** A compact percentage with an icon that stays legible in the rail. */
export function SystemWidget({ kind, iconOnly, expanded, onClick }: {
  kind: "cpu" | "memory";
  iconOnly: boolean;
  expanded: boolean;
  onClick: MouseEventHandler<HTMLButtonElement>;
}) {
  const percent = useContext(kind === "cpu" ? CpuPercent : MemoryPercent);
  const label = kind === "cpu" ? "CPU" : "Memory";
  // An icon-only reading gets no updates, so it names only its panel.
  const description = iconOnly ? label : percent === null ? `${label} unavailable` : `${label}: ${percent}%`;
  return (
    <button type="button" className={`bar-slot bar-system-reading bar-system-${kind}`} aria-label={description}
      title={description} aria-haspopup="dialog" aria-expanded={expanded} data-panel-trigger onClick={onClick}>
      {kind === "cpu" ? (
        <svg className="i bar-cpu-chip" viewBox="0 0 16 16" aria-hidden="true">
          <rect x="3.5" y="3.5" width="9" height="9" rx="1.5" />
          <rect x="6" y="6" width="4" height="4" rx="0.5" />
          <path d="M6 1.5v2m4-2v2M6 12.5v2m4-2v2M1.5 6h2m-2 4h2M12.5 6h2m-2 4h2" />
        </svg>
      ) : (
        <svg className="i bar-memory-stick" viewBox="0 0 16 16" aria-hidden="true">
          <rect x="1.5" y="4" width="13" height="6.5" rx="1" />
          <path d="M4 6.5v1.5m2.67-1.5v1.5m2.66-1.5v1.5M12 6.5v1.5M3 10.5V12m2.5-1.5V12m5-1.5V12m2.5-1.5V12" />
        </svg>
      )}
      {!iconOnly && <PercentGlyphs percent={percent} />}
    </button>
  );
}
