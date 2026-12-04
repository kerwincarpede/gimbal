import { createContext, useContext, type ReactNode } from "react";
import { useSystemReading } from "./useSystemReading";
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
      <MemoryPercent value={reading?.memory?.usedPercent ?? null}>{children}</MemoryPercent>
    </CpuPercent>
  );
}

/** A compact percentage with an icon that stays legible in the rail. */
export function SystemWidget({ kind }: { kind: "cpu" | "memory" }) {
  const percent = useContext(kind === "cpu" ? CpuPercent : MemoryPercent);
  const label = kind === "cpu" ? "CPU" : "Memory";
  const description = percent === null ? `${label} unavailable` : `${label}: ${percent}%`;
  return (
    <span className={`bar-system-reading bar-system-${kind}`} role="img" aria-label={description} title={description}>
      {kind === "cpu" ? (
        <svg className="i" viewBox="0 0 24 16" aria-hidden="true">
          <path d="M1 11l3-2 3 1 4-4 4 2 4-4 3 2h1" />
        </svg>
      ) : (
        <svg className="i" viewBox="0 0 16 16" aria-hidden="true">
          <rect x="3" y="3" width="10" height="10" rx="2" />
          <path d="M5 1v2m3-2v2m3-2v2M5 13v2m3-2v2m3-2v2" />
        </svg>
      )}
      <PercentGlyphs percent={percent} />
    </span>
  );
}
