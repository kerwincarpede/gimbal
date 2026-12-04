import type { MouseEventHandler } from "react";
import { Icon } from "../../app/icons";
import type { BarFrontApp } from "../api";
import "./front-app.css";

/** The app's icon, or a plain one when macOS gave none. */
export function AppIcon({ icon, className = "" }: { icon: string | null; className?: string }) {
  return icon
    ? <img className={`bar-app-icon ${className}`} src={icon} alt="" draggable={false} />
    : <span className={`bar-app-icon bar-app-icon-blank ${className}`} aria-hidden="true"><Icon name="app" /></span>;
}

/** The app in front. On a narrow display or a rail only its icon shows, so the bar keeps its room. */
export function FrontAppWidget({ app, iconOnly, expanded, onClick }: {
  app: BarFrontApp;
  iconOnly: boolean;
  expanded: boolean;
  onClick: MouseEventHandler<HTMLButtonElement>;
}) {
  return (
    <button type="button" className="bar-slot bar-front-app" aria-label={`${app.name}, front app`} title={app.name}
      aria-haspopup="dialog" aria-expanded={expanded} data-panel-trigger onClick={onClick}>
      <AppIcon icon={app.icon} />
      {!iconOnly && <span className="bar-front-app-name">{app.name}</span>}
    </button>
  );
}
