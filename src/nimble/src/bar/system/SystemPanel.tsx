import { useContext, useState, type CSSProperties } from "react";
import { initials, tileTone } from "../../workspace/apps";
import { PanelHeader } from "../panels/PanelHeader";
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
  // Performance cores come first, then efficiency; without counts they share one group.
  const split = coreCounts ? Math.min(coreCounts.performance, coreLoad.length) : coreLoad.length;
  const groups = coreCounts
    ? [{ key: "performance", label: "Performance", load: coreLoad.slice(0, split), first: 0 }, { key: "efficiency", label: "Efficiency", load: coreLoad.slice(split), first: split }]
    : [{ key: "cores", label: null, load: coreLoad, first: 0 }];
  return (
    <section className="bar-system-card" aria-label="CPU">
      <PanelHeader title="CPU" subtitle="Last minute, every 2 s">
        {percent !== null && <span className="bar-chip bar-system-pressure" data-level={loadLevel(percent)}>{loadLabel[loadLevel(percent)]}</span>}
      </PanelHeader>
      <div className="bar-hero">
        <strong>{percent === null ? "—" : <>{percent}<small>%</small></>}</strong>
        <span>
          {cores > 0 ? `${cores} ${cores === 1 ? "core" : "cores"}` : "Per-core load"}
          {coreCounts && <><br />{coreCounts.performance} performance · {coreCounts.efficiency} efficiency</>}
        </span>
      </div>
      <HistoryChart label="CPU use over the last minute" samples={history} scale={["100%", "50%"]}
        describe={(value) => `${value}%`} marks caption={plot ? `average ${plot.average}%` : undefined} />
      {coreLoad.length > 0 && (
        <div className="bar-system-cores" role="group" aria-label="Load by core">
          {groups.filter((group) => group.load.length > 0).map((group) => (
            <div key={group.key} className="bar-system-core-group" data-kind={group.key} style={{ flexGrow: group.load.length }}>
              <div className="bar-system-core-bars">
                {group.load.map((load, index) => {
                  const label = `Core ${group.first + index + 1}: ${load === null ? "unavailable" : `${load}%`}`;
                  return (
                    <span key={index} role="img" aria-label={label} title={label} className="bar-system-core" data-hot={(load ?? 0) > 60 || undefined}>
                      <span style={{ height: `${load ?? 0}%` }} />
                    </span>
                  );
                })}
              </div>
              {group.label && <span className="bar-panel-caps bar-system-core-label">{group.label}</span>}
            </div>
          ))}
        </div>
      )}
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
      <PanelHeader title="Memory" subtitle="Used out of installed">
        <span className="bar-chip bar-system-pressure" data-level={pressure ?? undefined}>
          {pressure ? pressureLabel[pressure] : "Pressure unavailable"}
        </span>
      </PanelHeader>
      <div className="bar-hero">
        <strong>{memory ? <>{decimal.format(memory.usedBytes / BYTES_PER_GB)}<small>GB</small></> : "—"}</strong>
        <span>
          {memory ? `of ${gb.format(memory.totalBytes / BYTES_PER_GB)} GB` : "Installed memory unavailable"}
          <br />
          <span className="bar-system-swap-line">Swap</span>{" "}
          <span className="bar-system-swap-value">{swap ? `${decimal.format(swap.usedBytes / BYTES_PER_GB)} of ${gb.format(swap.totalBytes / BYTES_PER_GB)} GB` : "—"}</span>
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
      {/* A fixed scale from nothing to all installed memory. */}
      <HistoryChart label="Memory use over the last minute" samples={reading?.memoryHistory ?? []} variant="memory" marks
        scale={[memory ? `${gb.format(memory.totalBytes / BYTES_PER_GB)} GB` : "100%"]}
        describe={(value) => memory ? `${decimal.format(value / 100 * memory.totalBytes / BYTES_PER_GB)} GB` : `${value}%`} />
    </section>
  );
}

function AppRank({ pid, name, index, share, value }: { pid: number; name: string; index: number; share: number; value: string }) {
  return (
    <li key={pid}>
      <span className="bar-app-rank">{index + 1}</span>
      <span className={`bar-app-tile bar-system-app-tile t${tileTone(name)}`} aria-hidden="true">{initials(name)}</span>
      <span className="bar-app-name" title={name}>{name}</span>
      <span className="bar-app-track" aria-hidden="true">
        <span style={{ width: `${Math.max(0, Math.min(100, share))}%`, "--i": index } as CSSProperties} />
      </span>
      <span className="bar-app-load">{value}</span>
    </li>
  );
}

const TOP = 10;

function BusiestApps({ apps }: { apps: SystemBusyApp[] | null }) {
  const shown = apps?.slice(0, TOP) ?? [];
  const most = Math.max(1, ...shown.map((app) => app.cpuTenths));
  return (
    <section className="bar-system-busiest" aria-label="Top apps by CPU">
      <h3 className="bar-panel-caps">Top 10 by CPU</h3>
      {shown.length ? (
        <ol className="bar-app-list" role="list">
          {shown.map(({ pid, name, cpuTenths }, index) => (
            <AppRank key={pid} pid={pid} name={name} index={index} share={100 * cpuTenths / most} value={`${decimal.format(cpuTenths / 10)}%`} />
          ))}
        </ol>
      ) : <p className="bar-panel-list-empty">{apps === null ? "Measuring app CPU use…" : "No active apps"}</p>}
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
    <>
      <CpuCard reading={reading} />
      <BusiestApps apps={reading?.detail?.busiestApps ?? null} />
      <ActivityMonitorFooter />
    </>
  );
}

function LargestApps({ apps, totalBytes }: { apps: SystemMemoryApp[] | null; totalBytes: number | null }) {
  const shown = apps?.slice(0, TOP) ?? [];
  const most = Math.max(1, ...shown.map((app) => app.bytes));
  return (
    <section className="bar-system-busiest" aria-label="Top apps by memory">
      <h3 className="bar-panel-caps">Top 10 by memory</h3>
      {shown.length ? (
        <ol className="bar-app-list" role="list">
          {shown.map(({ pid, name, bytes }, index) => (
            <AppRank key={pid} pid={pid} name={name} index={index} share={totalBytes ? 100 * bytes / most : 0} value={`${decimal.format(bytes / BYTES_PER_GB)} GB`} />
          ))}
        </ol>
      ) : <p className="bar-panel-list-empty">{apps === null ? "Measuring app memory…" : "No apps using memory"}</p>}
    </section>
  );
}

/** Used of total, pressure, the breakdown, history and the apps using the most memory. */
export function MemoryPanel() {
  const reading = useContext(SystemPanelReading);
  return (
    <>
      <MemoryCard reading={reading} />
      <LargestApps apps={reading?.detail?.largestApps ?? null} totalBytes={reading?.memory?.totalBytes ?? null} />
      <ActivityMonitorFooter />
    </>
  );
}
