import { useEffect, useRef, useState } from "react";
import { runtime } from "../../runtime/api";
import type { BarFrontApp } from "../api";
import { menus, type AppRequest, type AppWindow, type FrontAppDetail } from "./api";
import { AppMenus } from "./AppMenus";
import { AppIcon } from "./FrontAppWidget";
import { focusFirstItem, moveMenuFocus } from "./menuKeys";
import "./front-app.css";

/** The front app's menus, its windows and the other apps in the current Workspace, with Hide and Quit. */
export function FrontAppPanel({ app, workspace, onRun }: {
  app: BarFrontApp;
  /** The Workspace showing on this display; null while window management is off. */
  workspace: string | null;
  onRun: (request: AppRequest) => void;
}) {
  const [detail, setDetail] = useState<FrontAppDetail | null>(null);
  const [failed, setFailed] = useState(false);
  const root = useRef<HTMLDivElement>(null);
  const list = useRef<HTMLDivElement>(null);

  // Windows are read once, while the panel is open.
  useEffect(() => {
    let disposed = false;
    menus({ kind: "frontApp", pid: app.pid, workspace })
      .then((value) => { if (!disposed) setDetail(value); })
      .catch(() => { if (!disposed) setFailed(true); });
    return () => { disposed = true; };
  }, [app.pid, workspace]);

  // Focus starts on Hide, so the keyboard reaches the panel as soon as it opens.
  useEffect(() => focusFirstItem(list.current), []);

  const windows = detail?.windows ?? [];
  const others = detail?.others ?? [];
  const named = (item: AppWindow) => item.title || "Untitled";
  return (
    <div ref={root} className="bar-front-panel" onKeyDown={(event) => moveMenuFocus(root.current, event)}>
      <div className="bar-front-header">
        <AppIcon icon={app.icon} className="bar-front-icon" />
        <div className="bar-front-title">{app.name}</div>
      </div>
      <AppMenus pid={app.pid} onRun={onRun} />
      <div ref={list} role="menu" aria-label={`${app.name} menu`} className="bar-front-menu">
        <div role="group" className="bar-front-group">
          <button type="button" role="menuitem" className="bar-front-item" aria-keyshortcuts="Meta+H"
            onClick={() => onRun({ kind: "hideApp", pid: app.pid })}>
            <span>Hide {app.name}</span>
            <span className="bar-front-hint" aria-hidden="true">⌘H</span>
          </button>
          <button type="button" role="menuitem" className="bar-front-item" aria-keyshortcuts="Meta+Q"
            onClick={() => onRun({ kind: "quitApp", pid: app.pid })}>
            <span>Quit {app.name}</span>
            <span className="bar-front-hint" aria-hidden="true">⌘Q</span>
          </button>
        </div>
        {windows.length > 0 && (
          <div role="group" aria-label="Windows" className="bar-front-group">
            <div className="bar-front-label" aria-hidden="true">Windows</div>
            {windows.map((item) => (
              <button key={item.id} type="button" role="menuitem" className="bar-front-item"
                data-minimized={item.minimized || undefined}
                onClick={() => onRun({ kind: "focusWindow", pid: app.pid, window: item.id, workspace: item.workspace })}>
                <span className="bar-front-window">{named(item)}</span>
                {item.workspace && <span className="bar-front-badge" title={`Workspace ${item.workspace}`}>{item.workspace}</span>}
              </button>
            ))}
          </div>
        )}
        {others.length > 0 && (
          <div role="group" aria-label={`Also in ${workspace}`} className="bar-front-group">
            <div className="bar-front-label" aria-hidden="true">Also in {workspace}</div>
            {others.map((other) => (
              <button key={other.bundleId} type="button" role="menuitem" className="bar-front-item"
                onClick={() => onRun({ kind: "activateApp", bundleId: other.bundleId })}>
                <span className="bar-front-other">
                  <AppIcon icon={other.icon} />
                  <span>{other.name}</span>
                </span>
                <span className="bar-front-count" title={`${other.windows} ${other.windows === 1 ? "window" : "windows"}`}>{other.windows}</span>
              </button>
            ))}
          </div>
        )}
        {detail && !detail.accessible && (
          <div className="bar-front-hint-box" role="group" aria-label="Accessibility">
            <span>Allow Nimble in Accessibility to list this app's windows.</span>
            <button type="button" role="menuitem" className="bar-front-link" onClick={() => void runtime({ kind: "openPermission", which: "accessibility" }).catch(() => {})}>
              Open Permissions
            </button>
          </div>
        )}
      </div>
      {failed && <div className="bar-front-hint-box" role="note">Could not read this app's windows.</div>}
    </div>
  );
}
