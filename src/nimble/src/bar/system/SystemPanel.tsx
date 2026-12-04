import { useContext, useState } from "react";
import { initials, tileTone } from "../../workspace/apps";
import { openActivityMonitor, type SystemBusyApp, type SystemPressure, type SystemReading } from "./api";
import { cpuHistoryPlot } from "./history";
import { SystemPanelReading } from "./useSystemReading";
import "./system-panel.css";

function CpuCard({ reading }: { reading: SystemReading | null }) {
  const plot = cpuHistoryPlot(reading?.cpuHistory ?? []);
  const percent = reading?.cpuPercent ?? null;
  const coreLoad = reading?.detail?.coreLoad ?? [];
  const coreCounts = reading?.detail?.coreCounts;
  const cores = coreLoad.length || (coreCounts ? coreCounts.performance + coreCounts.efficiency : 0);
  return (
    <section className="bar-system-card" aria-label="CPU">
      <div className="bar-system-headline">
        <h3>CPU</h3>
        <strong>{percent === null ? "—" : `${percent}%`}</strong>
        {plot && <span>average {plot.average}% · peak {plot.peak}%</span>}
      </div>
      <svg className="bar-system-chart" role="img" aria-label="CPU use over the last minute"
        viewBox="0 0 120 100" preserveAspectRatio="none">
        {plot && <>
          <polygon points={plot.fill} />
          <polyline points={plot.stroke} vectorEffect="non-scaling-stroke" />
        </>}
      </svg>
      <div className="bar-system-core-caption">
        <span>{cores > 0 ? `${cores} ${cores === 1 ? "core" : "cores"}` : "Per-core load"}</span>
        {coreCounts && <span>{coreCounts.performance} performance · {coreCounts.efficiency} efficiency</span>}
      </div>
      <div className="bar-system-cores" role="group" aria-label="Load by core">
        {coreLoad.map((load, index) => {
          const label = `Core ${index + 1}: ${load === null ? "unavailable" : `${load}%`}`;
          return (
            <span key={index} role="img" aria-label={label} title={label} className="bar-system-core">
              <span style={{ height: `${load ?? 0}%` }} />
            </span>
          );
        })}
      </div>
    </section>
  );
}

const BYTES_PER_GB = 1024 ** 3;
const gb = new Intl.NumberFormat(undefined, { maximumFractionDigits: 1 });
const decimal = new Intl.NumberFormat(undefined, { minimumFractionDigits: 1, maximumFractionDigits: 1 });

const pressureLabel: Record<SystemPressure, string> = {
  normal: "Normal pressure",
  warning: "Pressure warning",
  critical: "Critical pressure",
};

const memoryParts = [
  { key: "appsBytes", label: "Apps", tone: "apps" },
  { key: "wiredBytes", label: "Wired", tone: "wired" },
  { key: "compressedBytes", label: "Compressed", tone: "compressed" },
  { key: "cachedBytes", label: "Cached files", tone: "cached" },
] as const;

function MemoryCard({ reading }: { reading: SystemReading | null }) {
  const memory = reading?.memory;
  const breakdown = reading?.detail?.memory;
  const pressure = reading?.detail?.pressure;
  return (
    <section className="bar-system-card" aria-label="Memory">
      <div className="bar-system-headline">
        <h3>RAM</h3>
        <strong>{memory ? decimal.format(memory.usedBytes / BYTES_PER_GB) : "—"}</strong>
        {memory && <span>of {gb.format(memory.totalBytes / BYTES_PER_GB)} GB · {memory.usedPercent}%</span>}
        <span className="bar-system-pressure" data-level={pressure ?? undefined}>
          {pressure ? pressureLabel[pressure] : "Pressure unavailable"}
        </span>
      </div>
      <div className="bar-system-memory-track" aria-hidden="true">
        {memory && breakdown && memoryParts.map(({ key, tone }) => (
          <span key={key} data-part={tone} style={{ width: `${100 * breakdown[key] / memory.totalBytes}%` }} />
        ))}
      </div>
      <dl className="bar-system-memory-details">
        {memoryParts.map(({ key, label, tone }) => (
          <div key={key}>
            <dt data-part={tone}>{label}</dt>
            <dd>{breakdown ? `${decimal.format(breakdown[key] / BYTES_PER_GB)} GB` : "—"}</dd>
          </div>
        ))}
      </dl>
    </section>
  );
}

function BusiestApps({ apps }: { apps: SystemBusyApp[] | null }) {
  return (
    <section className="bar-system-busiest" aria-label="Busiest apps">
      <h3>Busiest apps</h3>
      {apps?.length ? (
        <ol role="list">
          {apps.map(({ pid, name, cpuTenths }) => (
            <li key={pid}>
              <span className={`bar-system-app-tile t${tileTone(name)}`} aria-hidden="true">{initials(name)}</span>
              <span className="bar-system-app-name" title={name}>{name}</span>
              <span className="bar-system-app-track" aria-hidden="true">
                <span style={{ width: `${cpuTenths / 10}%` }} />
              </span>
              <span className="bar-system-app-load">{decimal.format(cpuTenths / 10)}%</span>
            </li>
          ))}
        </ol>
      ) : <p>{apps === null ? "Measuring app CPU use…" : "No active apps"}</p>}
    </section>
  );
}

/** Shows the details carried alongside the bar's CPU and memory readings. */
export function SystemPanel() {
  const reading = useContext(SystemPanelReading);
  const [launchFailed, setLaunchFailed] = useState(false);
  const launch = () => {
    setLaunchFailed(false);
    void openActivityMonitor().catch(() => setLaunchFailed(true));
  };
  return (
    <div className="bar-system-panel">
      <CpuCard reading={reading} />
      <MemoryCard reading={reading} />
      <BusiestApps apps={reading?.detail?.busiestApps ?? null} />
      <footer className="bar-system-footer">
        {launchFailed && <span role="alert">Could not open Activity Monitor.</span>}
        <button type="button" onClick={launch}>Open Activity Monitor <span aria-hidden="true">↗</span></button>
      </footer>
    </div>
  );
}
