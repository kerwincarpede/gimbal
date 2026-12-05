import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";
import { ACTIVATION_EVENT, workspace, type Activation, type WorkspaceSnapshot } from "./api";

export function useActivation() {
  const [activation, setActivation] = useState<Activation | null>(null);
  const [busy, setBusy] = useState(false);
  const [requestError, setRequestError] = useState<string | null>(null);
  const [statusError, setStatusError] = useState<string | null>(null);
  const [announced, setAnnounced] = useState(0);
  const running = activation?.state === "running" || activation?.state === "cancelling";

  useEffect(() => {
    const stop = listen(ACTIVATION_EVENT, () => setAnnounced((count) => count + 1));
    return () => {
      void stop.then((unlisten) => unlisten()).catch(() => {});
    };
  }, []);

  useEffect(() => {
    if (busy) return;
    let current = true;
    let timer: ReturnType<typeof setTimeout>;
    const refresh = async () => {
      let again = running;
      try {
        const next = await workspace({ kind: "activation" });
        if (!current) return;
        setActivation(next);
        setStatusError(null);
        again = next?.state === "running" || next?.state === "cancelling";
      } catch (reason) {
        if (!current) return;
        setStatusError(String(reason));
      }
      if (again) timer = setTimeout(() => void refresh(), 250);
    };
    void refresh();
    return () => {
      current = false;
      clearTimeout(timer);
    };
  }, [busy, running, announced]);

  const send = async (request: Parameters<typeof workspace<"activate" | "switch" | "restore" | "cancel">>[0]) => {
    setBusy(true);
    setRequestError(null);
    try {
      setActivation(await workspace(request));
    } catch (reason) {
      setRequestError(String(reason));
    } finally {
      setBusy(false);
    }
  };

  return {
    activation,
    active: busy || running,
    busy,
    error: requestError ?? statusError,
    activate: (profileId: string, snapshot: WorkspaceSnapshot) =>
      send({
        kind: "activate",
        profileId,
        folder: snapshot.folder,
        basedOn: snapshot.revision,
      }),
    switchBench: (profileId: string, snapshot: WorkspaceSnapshot) =>
      send({
        kind: "switch",
        profileId,
        folder: snapshot.folder,
        basedOn: snapshot.revision,
      }),
    restore: (profileId: string, snapshot: WorkspaceSnapshot) =>
      send({
        kind: "restore",
        profileId,
        folder: snapshot.folder,
        basedOn: snapshot.revision,
      }),
    cancel: (id: number) => send({ kind: "cancel", id }),
  };
}
