import { useId, useLayoutEffect, useRef, type KeyboardEvent } from "react";
import { keyLabel } from "../../app/keys";
import { initials, tileTone } from "../../workspace/apps";
import type { BarOverview, BarOverviewWorkspace } from "../api";
import "./overview.css";

function OverviewCard({ workspace, current, onSwitch }: {
  workspace: BarOverviewWorkspace;
  current: boolean;
  onSwitch: (name: string) => void;
}) {
  const description = useId();
  const { name, tiles, showing, windows, chord } = workspace;
  const empty = windows === 0;
  const count = `${windows} ${windows === 1 ? "window" : "windows"}`;
  const position = current ? "Current" : showing ? "Showing" : null;
  const key = chord ? keyLabel(chord, "macos") : null;

  return (
    <button
      className="bar-overview-card"
      type="button"
      aria-label={name}
      aria-describedby={description}
      aria-current={current || undefined}
      data-empty={empty || undefined}
      onClick={() => onSwitch(name)}
    >
      <span className="bar-overview-thumbnail" aria-hidden="true">
        {tiles.map((tile) => (
          <span
            key={tile.id}
            className={`bar-overview-tile t${tileTone(tile.app)}`}
            title={tile.app}
            style={{
              left: `${tile.x * 100}%`,
              top: `${tile.y * 100}%`,
              width: `${tile.width * 100}%`,
              height: `${tile.height * 100}%`,
            }}
          >
            {initials(tile.app)}
          </span>
        ))}
      </span>
      <span className="bar-overview-name" title={name}>{name}</span>
      <span id={description} hidden>{[count, position, empty ? "Empty" : null, key].filter(Boolean).join(", ")}</span>
      <span className="bar-overview-details" aria-hidden="true">
        <span>{count}</span>
        {position && <span className="bar-overview-badge">{position}</span>}
        {empty && <span className="bar-overview-badge">Empty</span>}
        {key && <kbd>{key}</kbd>}
      </span>
    </button>
  );
}

function reveal(card: HTMLButtonElement | null | undefined) {
  card?.focus({ preventScroll: true });
  card?.scrollIntoView?.({ block: "nearest", inline: "nearest" });
}

function navigate(event: KeyboardEvent<HTMLDivElement>) {
  const card = event.target;
  if (!(card instanceof HTMLButtonElement)) return;
  const rows = Array.from(event.currentTarget.querySelectorAll(".bar-overview-row")).map(
    (row) => Array.from(row.querySelectorAll("button")),
  );
  const rowIndex = rows.findIndex((row) => row.includes(card));
  if (rowIndex < 0) return;
  const column = rows[rowIndex].indexOf(card);
  const rowStep = event.key === "ArrowUp" ? -1 : event.key === "ArrowDown" ? 1 : 0;
  const colStep = event.key === "ArrowLeft" ? -1 : event.key === "ArrowRight" ? 1 : 0;
  if (event.key === "Enter") {
    event.preventDefault();
    card.click();
  } else if (rowStep || colStep) {
    event.preventDefault();
    const row = rows[rowIndex + rowStep];
    if (row) reveal(row[Math.min(column + colStep, row.length - 1)]);
  }
}

/** Shows one horizontally scrollable row of Workspace layouts per display. */
export function Overview({ data, displayId, onSwitch }: {
  data: BarOverview | null;
  displayId: string;
  onSwitch: (name: string) => void;
}) {
  const root = useRef<HTMLDivElement>(null);
  const ready = Boolean(data);
  useLayoutEffect(() => {
    if (!ready) return;
    reveal(root.current?.querySelector<HTMLButtonElement>("button[aria-current]")
      ?? root.current?.querySelector<HTMLButtonElement>("button"));
  }, [ready]);

  if (!data) return <p role="status" className="bar-overview-status">Loading Workspaces…</p>;
  const displays = [
    ...data.displays.filter((display) => display.id === displayId),
    ...data.displays.filter((display) => display.id !== displayId),
  ];
  if (displays.length === 0) return <p className="bar-overview-status">No Workspaces</p>;

  return (
    <div ref={root} className="bar-overview" onKeyDown={navigate}>
      {displays.map((display) => (
        <section key={display.id} aria-label={display.name}>
          <h3>{display.name}</h3>
          <div className="bar-overview-row">
            {display.workspaces.map((workspace) => <OverviewCard
              key={workspace.name}
              workspace={workspace}
              current={display.id === displayId && workspace.showing}
              onSwitch={onSwitch}
            />)}
          </div>
        </section>
      ))}
    </div>
  );
}
