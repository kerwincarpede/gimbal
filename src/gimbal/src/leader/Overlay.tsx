import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useState, type KeyboardEvent } from "react";
import { ACTIVATE_EVENT, ERROR_EVENT, leader } from "./api";
import { breadcrumbs, itemsAt, step } from "./navigation";
import type { LeaderConfig } from "./types";
import "./leader.css";

interface Props {
  config: LeaderConfig;
}

/**
 * The leader overlay: an indicator at once, the options after the help
 * delay. Keys only navigate here; running an action is the backend's job.
 */
export default function Overlay({ config }: Props) {
  const [path, setPath] = useState<string[]>([]);
  const [helpShown, setHelpShown] = useState(false);
  const [feedback, setFeedback] = useState<string | null>(null);
  const [typed, setTyped] = useState(0);

  const reset = useCallback(() => {
    setPath([]);
    setFeedback(null);
    setHelpShown(false);
  }, []);

  useEffect(() => {
    const stops = [
      listen(ACTIVATE_EVENT, reset),
      // A run that failed after the overlay closed reopens it with the reason.
      listen<string>(ERROR_EVENT, (event) => setFeedback(event.payload)),
    ];
    return () => {
      for (const stop of stops) void stop.then((unlisten) => unlisten()).catch(() => {});
    };
  }, [reset]);

  // Each key restarts the delay; the path stays where it is.
  useEffect(() => {
    if (config.helpMode !== "delayed" || helpShown) return;
    const timer = setTimeout(() => setHelpShown(true), config.helpDelayMs);
    return () => clearTimeout(timer);
  }, [config.helpMode, config.helpDelayMs, helpShown, typed]);

  const onKey = (event: KeyboardEvent) => {
    event.preventDefault();
    setTyped((n) => n + 1);
    const next = step(config.items, path, event.key);
    switch (next.kind) {
      case "enter":
      case "up":
        setPath(next.path);
        setFeedback(null);
        break;
      case "help":
        setHelpShown(true);
        break;
      case "unknown":
        setFeedback(`Nothing on ${next.key}`);
        break;
      case "cancel":
        reset();
        void leader({ kind: "dismiss" }).catch(() => {});
        break;
      case "run":
        reset();
        // A refusal (untrusted, unavailable) comes back while the overlay is still open.
        leader({ kind: "run", keys: next.keys }).catch((error: unknown) => setFeedback(String(error)));
        break;
    }
  };

  const showing = config.helpMode === "always" || (config.helpMode !== "never" && helpShown);
  const items = itemsAt(config.items, path) ?? [];
  const crumbs = ["Leader", ...breadcrumbs(config.items, path)];

  return (
    <div className="overlay" role="dialog" aria-label="Leader menu" tabIndex={0} autoFocus onKeyDown={onKey}>
      <nav aria-label="Menu path" className="overlay-crumbs">
        {crumbs.join(" › ")}
      </nav>
      {feedback && (
        <p role="status" className="overlay-feedback">
          {feedback}
        </p>
      )}
      {showing && (
        <ul className="overlay-help" aria-label="Options">
          {items.map((item) => (
            <li key={item.key}>
              <kbd>{item.key}</kbd> {item.type === "submenu" ? `${item.label} …` : item.action.label}
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
