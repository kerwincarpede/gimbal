import "./system.css";

/** A compact percentage with an icon that stays legible in the rail. */
export function SystemWidget({ kind, percent }: { kind: "cpu" | "memory"; percent: number | null }) {
  const label = kind === "cpu" ? "CPU" : "Memory";
  const value = percent === null ? "—" : `${percent}%`;
  const description = percent === null ? `${label} unavailable` : `${label}: ${value}`;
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
      <span className="bar-system-value">{value}</span>
    </span>
  );
}
