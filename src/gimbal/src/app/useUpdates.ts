import { useCallback, useEffect, useRef, useState } from "react";
import { appInfo } from "./api";
import { checkForUpdate, setUpdateChannel, updateChannel, type AvailableUpdate, type UpdateChannel } from "./updates";

/** How often a running Gimbal checks again after the startup check. */
export const CHECK_EVERY_MS = 6 * 60 * 60 * 1000;

/** What the last check came to. */
export type CheckState = "checking" | "done" | "failed";

/** This copy's version and channel, and what checking for updates found. */
export interface Updates {
  /** The running version, or null until it is known. */
  version: string | null;
  /** The chosen channel, or null until it is known. */
  channel: UpdateChannel | null;
  /** The newer version the last check found, or null. */
  available: AvailableUpdate | null;
  state: CheckState;
  /** Why the last check failed, when it did. */
  error: string | null;
  /** Whether the Install and restart prompt shows. */
  prompting: boolean;
  /** Checks now and asks about any update it finds. */
  check: () => Promise<void>;
  /** Switches channel and checks it straight away. */
  setChannel: (channel: UpdateChannel) => Promise<void>;
  /** Shows the prompt for the update already found. */
  showPrompt: () => void;
  /** Not now: closes the prompt. Later automatic checks don't ask about this version again. */
  dismiss: () => void;
}

/**
 * Checks at startup, every few hours and when asked. An automatic check
 * opens the prompt unless the user already said Not now to that version.
 */
export function useUpdates(): Updates {
  const [version, setVersion] = useState<string | null>(null);
  const [channel, setChannelState] = useState<UpdateChannel | null>(null);
  const [available, setAvailable] = useState<AvailableUpdate | null>(null);
  const [state, setState] = useState<CheckState>("checking");
  const [error, setError] = useState<string | null>(null);
  const [prompting, setPrompting] = useState(false);
  const declined = useRef<string | null>(null);
  // Only the newest check counts, so a slow one never overwrites a later one.
  const latest = useRef(0);

  // Settles a check already marked as running.
  const settle = useCallback((asked: boolean) => {
    const id = ++latest.current;
    return checkForUpdate().then(
      (found) => {
        if (id !== latest.current) return;
        setAvailable(found);
        setError(null);
        setState("done");
        if (found && (asked || found.version !== declined.current)) setPrompting(true);
        if (!found) setPrompting(false);
      },
      (e: unknown) => {
        if (id !== latest.current) return;
        setError(String(e));
        setState("failed");
      },
    );
  }, []);

  const run = useCallback((asked: boolean) => {
    setState("checking");
    return settle(asked);
  }, [settle]);

  useEffect(() => {
    const checks = latest;
    appInfo().then((info) => setVersion(info.version)).catch(() => {});
    updateChannel().then(setChannelState).catch(() => setChannelState("stable"));
    // The state starts as checking.
    void settle(false);
    const timer = window.setInterval(() => void run(false), CHECK_EVERY_MS);
    return () => {
      window.clearInterval(timer);
      // A check still running when the window goes keeps nothing.
      checks.current++;
    };
  }, [run, settle]);

  const setChannel = useCallback(async (next: UpdateChannel) => {
    await setUpdateChannel(next);
    setChannelState(next);
    setAvailable(null);
    setPrompting(false);
    declined.current = null;
    await run(false);
  }, [run]);

  const check = useCallback(() => run(true), [run]);
  const showPrompt = useCallback(() => setPrompting(true), []);
  const dismiss = useCallback(() => {
    setPrompting(false);
    declined.current = available?.version ?? null;
  }, [available]);

  return { version, channel, available, state, error, prompting, check, setChannel, showPrompt, dismiss };
}

/** The channel's name as the UI shows it. */
export function channelName(channel: UpdateChannel): string {
  return channel === "edge" ? "Edge" : "Stable";
}
