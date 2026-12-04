import { Icon } from "../../app/icons";
import type { BarFrontApp } from "../api";
import "./front-app.css";

/** The app in front, as plain content. On a narrow display or a rail only its icon shows, so the bar keeps its room. */
export function FrontAppWidget({ app, iconOnly }: { app: BarFrontApp; iconOnly: boolean }) {
  return (
    <div className="bar-front-app" role="group" aria-label="Front app" title={app.name}>
      {app.icon
        ? <img className="bar-app-icon" src={app.icon} alt="" draggable={false} />
        : <span className="bar-app-icon bar-app-icon-blank" aria-hidden="true"><Icon name="app" /></span>}
      <span className={iconOnly ? "bar-front-app-name visually-hidden" : "bar-front-app-name"}>{app.name}</span>
    </div>
  );
}
