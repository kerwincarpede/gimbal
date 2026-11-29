import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useRef, useState, type KeyboardEvent } from "react";
import { ACTIVATE_EVENT, ERROR_EVENT, leader } from "./api";
import { breadcrumbs, isModifierKey, itemLabel, itemsAt, step } from "./navigation";
import type { Activation, LeaderConfig } from "./types";
import "./leader.css";

interface Props {
  config: LeaderConfig;
  revision?: string;
  initialPath?: string[];
}

/**
 * The leader overlay: an indicator at once, the options after the help
 * delay. Keys only navigate here; running an action is the backend's job.
 */
export default function Overlay({ config, revision, initialPath }: Props) {
  const [path, setPath] = useState<string[]>(() => initialPath ?? []);
  const [helpShown, setHelpShown] = useState(false);
  const [feedback, setFeedback] = useState<string | null>(null);
  const [typed, setTyped] = useState(0);
  // A result reported after the menu closed is only read: keys never run
  // or navigate from it until a trigger opens the menu again.
  const [reporting, setReporting] = useState(false);
  // Keys reach the menu only while it has focus, and `autoFocus` does not
  // focus a div, so it is focused each time the overlay opens.
  const root = useRef<HTMLDivElement>(null);
  const focus = useCallback(() => root.current?.focus(), []);

  const reset = useCallback((nextPath: string[] = []) => {
    setPath(nextPath);
    setFeedback(null);
    setHelpShown(false);
    setReporting(false);
  }, []);

  useEffect(() => {
    focus();
    const stops = [
      listen<Partial<Activation> | null | undefined>(ACTIVATE_EVENT, (event) => {
        reset(event.payload?.path ?? []);
        focus();
      }),
      // A run that failed after the overlay closed reopens it with the reason.
      listen<string>(ERROR_EVENT, (event) => {
        setFeedback(event.payload);
        setReporting(true);
        focus();
      }),
    ];
    return () => {
      for (const stop of stops) void stop.then((unlisten) => unlisten()).catch(() => {});
    };
  }, [reset, focus]);

  // Each key restarts the delay; the path stays where it is.
  useEffect(() => {
    if (config.helpMode !== "delayed" || helpShown) return;
    const timer = setTimeout(() => setHelpShown(true), config.helpDelayMs);
    return () => clearTimeout(timer);
  }, [config.helpMode, config.helpDelayMs, helpShown, typed]);

  const onKey = (event: KeyboardEvent) => {
    event.preventDefault();
    // Shift on its own is not a choice; the `?` it produces is.
    if (isModifierKey(event.key)) return;
    if (reporting) {
      if (event.key === "Escape" || event.key === "Backspace") {
        reset();
        void leader({ kind: "dismiss" }).catch(() => {});
      }
      return;
    }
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
        leader(revision ? { kind: "run", keys: next.keys, revision } : { kind: "run", keys: next.keys })
          .catch((error: unknown) => setFeedback(String(error)));
        break;
    }
  };

  const showing = !reporting && (config.helpMode === "always" || (config.helpMode !== "never" && helpShown));
  const items = itemsAt(config.items, path) ?? [];
  const crumbs = ["Leader", ...breadcrumbs(config.items, path)];

  return (
    <div ref={root} className="overlay" role="dialog" aria-label="Leader menu" tabIndex={-1} onKeyDown={onKey}>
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
              <kbd>{item.key}</kbd> {itemLabel(item)}
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
