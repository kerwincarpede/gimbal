import { useCallback, useEffect, useRef, useState } from "react";
import { appInfo } from "./api";
import {
  checkForUpdate,
  installUpdate,
  setUpdateChannel,
  updateChannel,
  type AvailableUpdate,
  type InstallProgress,
  type UpdateChannel,
} from "./updates";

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
  /** The download's progress while an update installs, or null. */
  installing: InstallProgress | null;
  /** Why the last install failed, when it did. */
  installError: string | null;
  /** Whether the Updates dialog is open. */
  dialog: boolean;
  /** Checks now and opens the Updates dialog to show what it finds. */
  check: () => Promise<void>;
  /** Switches channel and checks it straight away. */
  setChannel: (channel: UpdateChannel) => Promise<void>;
  /** Installs the update found, showing its progress in the Updates dialog. */
  install: () => Promise<void>;
  /** Opens the Updates dialog. */
  openDialog: () => void;
  /** Closes the Updates dialog. The update stays on offer in the toolbar. */
  closeDialog: () => void;
}

/**
 * Checks at startup, every few hours and when asked. An automatic check
 * never opens anything: the toolbar shows when there is an update, and the
 * Updates dialog opens only when the user asks.
 */
export function useUpdates(): Updates {
  const [version, setVersion] = useState<string | null>(null);
  const [channel, setChannelState] = useState<UpdateChannel | null>(null);
  const [available, setAvailable] = useState<AvailableUpdate | null>(null);
  const [state, setState] = useState<CheckState>("checking");
  const [error, setError] = useState<string | null>(null);
  const [installing, setInstalling] = useState<InstallProgress | null>(null);
  const [installError, setInstallError] = useState<string | null>(null);
  const [dialog, setDialog] = useState(false);
  // Only the newest check counts, so a slow one never overwrites a later one.
  const latest = useRef(0);
  const busy = useRef(false);

  // Settles a check already marked as running.
  const settle = useCallback(() => {
    const id = ++latest.current;
    return checkForUpdate().then(
      (found) => {
        if (id !== latest.current) return;
        setAvailable(found);
        setError(null);
        setInstallError(null);
        setState("done");
      },
      (e: unknown) => {
        if (id !== latest.current) return;
        setError(String(e));
        setState("failed");
      },
    );
  }, []);

  const run = useCallback(() => {
    // An install under way keeps its update.
    if (busy.current) return Promise.resolve();
    setState("checking");
    return settle();
  }, [settle]);

  useEffect(() => {
    const checks = latest;
    appInfo().then((info) => setVersion(info.version)).catch(() => {});
    updateChannel().then(setChannelState).catch(() => setChannelState("stable"));
    // The state starts as checking.
    void settle();
    const timer = window.setInterval(() => void run(), CHECK_EVERY_MS);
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
    await run();
  }, [run]);

  const check = useCallback(() => {
    setDialog(true);
    setInstallError(null);
    return run();
  }, [run]);

  const install = useCallback(async () => {
    if (!available || busy.current) return;
    busy.current = true;
    setDialog(true);
    setInstallError(null);
    setInstalling({ downloaded: 0, total: null });
    try {
      // A real update restarts Gimbal before this resolves.
      await installUpdate(available, setInstalling);
      // Only a fake update gets here: it is done, so nothing is on offer.
      setAvailable(null);
      setDialog(false);
    } catch (e) {
      setInstallError(String(e));
    } finally {
      busy.current = false;
      setInstalling(null);
    }
  }, [available]);

  const openDialog = useCallback(() => setDialog(true), []);
  const closeDialog = useCallback(() => setDialog(false), []);

  return { version, channel, available, state, error, installing, installError, dialog, check, setChannel, install, openDialog, closeDialog };
}

/** The channel's name as the UI shows it. */
export function channelName(channel: UpdateChannel): string {
  return channel === "edge" ? "Edge" : "Stable";
}
