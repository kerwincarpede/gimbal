import { useContext, useState } from "react";
import { initials, tileTone } from "../../workspace/apps";
import { openActivityMonitor, type SystemBusyApp, type SystemMemoryApp, type SystemPressure, type SystemReading } from "./api";
import { cpuHistoryPlot } from "./history";
import { HistoryChart } from "./HistoryChart";
import { SystemPanelReading } from "./useSystemReading";
import "./system-panel.css";

/** The CPU panel's chip, as in the studio: how busy the processor is now. */
function loadLevel(percent: number): SystemPressure {
  return percent >= 90 ? "critical" : percent >= 70 ? "warning" : "normal";
}

const loadLabel: Record<SystemPressure, string> = {
  normal: "Normal load",
  warning: "High load",
  critical: "Very high load",
};

function CpuCard({ reading }: { reading: SystemReading | null }) {
  const history = reading?.cpuHistory ?? [];
  const plot = cpuHistoryPlot(history, 100);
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
        {percent !== null && <span className="bar-system-pressure" data-level={loadLevel(percent)}>{loadLabel[loadLevel(percent)]}</span>}
      </div>
      <HistoryChart label="CPU use over the last minute" samples={history} scale={["100%", "0%"]}
        describe={(value) => `${value}%`} marks />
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
  const swap = reading?.detail?.swap;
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
      {/* A fixed scale from nothing to all installed memory. */}
      <HistoryChart label="Memory use over the last minute" samples={reading?.memoryHistory ?? []}
        scale={[memory ? `${gb.format(memory.totalBytes / BYTES_PER_GB)} GB` : "100%", memory ? "0 GB" : "0%"]}
        describe={(value) => memory ? `${decimal.format(value / 100 * memory.totalBytes / BYTES_PER_GB)} GB` : `${value}%`} />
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
        <div>
          <dt>Swap</dt>
          <dd>{swap ? `${decimal.format(swap.usedBytes / BYTES_PER_GB)} of ${gb.format(swap.totalBytes / BYTES_PER_GB)} GB` : "—"}</dd>
        </div>
      </dl>
    </section>
  );
}

function BusiestApps({ apps }: { apps: SystemBusyApp[] | null }) {
  return (
    <section className="bar-system-busiest" aria-label="Top apps by CPU">
      <h3>Top apps</h3>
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

function ActivityMonitorFooter() {
  const [launchFailed, setLaunchFailed] = useState(false);
  const launch = () => {
    setLaunchFailed(false);
    void openActivityMonitor().catch(() => setLaunchFailed(true));
  };
  return (
    <footer className="bar-system-footer">
      {launchFailed && <span role="alert">Could not open Activity Monitor.</span>}
      <button type="button" onClick={launch}>Open Activity Monitor <span aria-hidden="true">↗</span></button>
    </footer>
  );
}

/** The CPU chart, cores and the apps using the most CPU. */
export function CpuPanel() {
  const reading = useContext(SystemPanelReading);
  return (
    <div className="bar-system-panel">
      <CpuCard reading={reading} />
      <BusiestApps apps={reading?.detail?.busiestApps ?? null} />
      <ActivityMonitorFooter />
    </div>
  );
}

function LargestApps({ apps, totalBytes }: { apps: SystemMemoryApp[] | null; totalBytes: number | null }) {
  return (
    <section className="bar-system-busiest" aria-label="Top apps by memory">
      <h3>Top apps</h3>
      {apps?.length ? (
        <ol role="list">
          {apps.map(({ pid, name, bytes }) => (
            <li key={pid}>
              <span className={`bar-system-app-tile t${tileTone(name)}`} aria-hidden="true">{initials(name)}</span>
              <span className="bar-system-app-name" title={name}>{name}</span>
              <span className="bar-system-app-track" aria-hidden="true">
                <span style={{ width: totalBytes ? `${Math.min(100, 100 * bytes / totalBytes)}%` : "0%" }} />
              </span>
              <span className="bar-system-app-load">{decimal.format(bytes / BYTES_PER_GB)} GB</span>
            </li>
          ))}
        </ol>
      ) : <p>{apps === null ? "Measuring app memory…" : "No apps using memory"}</p>}
    </section>
  );
}

/** Used of total, pressure, history, the breakdown, swap and the apps using the most memory. */
export function MemoryPanel() {
  const reading = useContext(SystemPanelReading);
  return (
    <div className="bar-system-panel">
      <MemoryCard reading={reading} />
      <LargestApps apps={reading?.detail?.largestApps ?? null} totalBytes={reading?.memory?.totalBytes ?? null} />
      <ActivityMonitorFooter />
    </div>
  );
}
