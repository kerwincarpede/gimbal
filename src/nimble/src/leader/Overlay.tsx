import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useRef, useState, type KeyboardEvent, type CSSProperties } from "react";
import { keyLabel } from "../app/keys";
import type { Platform } from "../runtime/types";
import { ACTIVATE_EVENT, ERROR_EVENT, leader as request } from "./api";
import { menuKeyOf, keyText } from "./menuKeys";
import { DEFAULT_MENU_SETTINGS, effectiveMotion, type MenuSettings } from "./menuSettings";
import { breadcrumbs, isModifierKey, itemsAt, step } from "./navigation";
import MenuBody, { type MenuView } from "./OverlayStyles";
import type { Activation, Leader } from "./types";
import "./overlay.css";

interface Props {
  leader: Leader;
  platform: Platform;
  revision?: string;
  initialPath?: string[];
  /** How the menu looks on this computer. */
  settings?: MenuSettings;
}

/** How long a chosen row flashes before the backend runs it and closes the menu. */
const FLASH_MS = 140;

/**
 * The leader overlay: a glass panel naming its leader in this computer's
 * style (Glass list, Key grid, Dock or Ring), as see-through, round and
 * lively as its settings say. Hints follow the leader's
 * own setting. Keys only navigate here; running an action is the backend's job.
 */
export default function Overlay({ leader, platform, revision, initialPath, settings = DEFAULT_MENU_SETTINGS }: Props) {
  const motion = effectiveMotion(settings.motion);
  const [path, setPath] = useState<string[]>(() => initialPath ?? []);
  const [helpShown, setHelpShown] = useState(false);
  const [feedback, setFeedback] = useState<string | null>(null);
  const [typed, setTyped] = useState(0);
  const [firing, setFiring] = useState<string | null>(null);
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
    setFiring(null);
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
    if (leader.helpMode !== "delayed" || helpShown) return;
    const timer = setTimeout(() => setHelpShown(true), leader.helpDelayMs);
    return () => clearTimeout(timer);
  }, [leader.helpMode, leader.helpDelayMs, helpShown, typed]);

  const run = (keys: string[], label: string) => {
    setFiring(keys[keys.length - 1]);
    setFeedback(`Opening ${label}`);
    const send = () => {
      reset();
      // A refusal (such as an unavailable action) comes back while the overlay is still open.
      request(revision ? { kind: "run", leaderId: leader.id, keys, revision } : { kind: "run", leaderId: leader.id, keys })
        .catch((error: unknown) => setFeedback(String(error)));
    };
    if (motion !== "lively") send();
    else setTimeout(send, FLASH_MS);
  };

  const press = (key: string) => {
    if (reporting) {
      if (key === "Escape" || key === "Backspace") {
        reset();
        void request({ kind: "dismiss" }).catch(() => {});
      }
      return;
    }
    if (firing) return;
    setTyped((n) => n + 1);
    const next = step(leader.items, path, key);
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
        setFeedback(`Nothing on ${keyText(next.key, platform)}`);
        // A gentle shake; you keep your place.
        if (motion === "lively" && typeof root.current?.animate === "function") {
          root.current.animate(
            [{ transform: "none" }, { transform: "translateX(-5px)" }, { transform: "translateX(4px)" }, { transform: "translateX(-2px)" }, { transform: "none" }],
            { duration: 280, easing: "cubic-bezier(.3,.7,.1,1)" },
          );
        }
        break;
      case "cancel":
        reset();
        void request({ kind: "dismiss" }).catch(() => {});
        break;
      case "run":
        run(next.keys, next.label);
        break;
    }
  };

  const onKey = (event: KeyboardEvent) => {
    event.preventDefault();
    // Shift on its own is not a choice; the `?` it produces is. A numpad
    // digit is its own key, apart from the digit above the letters.
    const key = isModifierKey(event.key) ? null : menuKeyOf(event, platform);
    if (key) press(key);
  };

  const showing = !reporting && (leader.helpMode === "always" || (leader.helpMode !== "never" && helpShown));
  // The menu takes keys out of sight (on a Mac) and comes into view only as
  // a reminder: once its hints are due, or when a key needs an answer.
  const answering = reporting || (feedback !== null && firing === null);
  const seen = showing || answering;
  useEffect(() => {
    if (seen) void request({ kind: "reveal" }).catch(() => {});
  }, [seen]);
  const items = itemsAt(leader.items, path) ?? [];
  const crumbs = [leader.name, ...breadcrumbs(leader.items, path)];
  const trigger = leader.trigger.key
    ? `${leader.trigger.mode === "tap" ? "Tap " : leader.trigger.mode === "hold" ? "Hold " : ""}${keyLabel(leader.trigger.key, platform)}`
    : "";

  const view: MenuView = { items, crumbs, trigger, feedback, showing, reporting, firing, platform, press };
  const style = settings.style;

  return (
    <div
      ref={root}
      className={`ov glass s-${style} m-${motion}`}
      style={{ "--ov-radius": `${settings.roundness}px`, "--ov-alpha": `${(100 - settings.seeThrough) / 100}` } as CSSProperties}
      data-motion={motion}
      data-style={style}
      role="dialog"
      aria-label={`${leader.name} leader menu`}
      tabIndex={-1}
      onKeyDown={onKey}
    >
      <MenuBody style={style} view={view} />
    </div>
  );
}
