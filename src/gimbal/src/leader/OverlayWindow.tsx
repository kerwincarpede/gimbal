import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";
import { runtime } from "../runtime/api";
import { ACTIVATE_EVENT } from "./api";
import Overlay from "./Overlay";
import { leaderConfigOf } from "./config";
import { defaultLeaderConfig, type Activation, type LeaderConfig } from "./types";

/** The overlay window: reads the saved menus, then shows the overlay. */
export default function OverlayWindow() {
  const [config, setConfig] = useState<LeaderConfig>(defaultLeaderConfig());
  const [revision, setRevision] = useState<string | undefined>(undefined);
  const [initialPath, setInitialPath] = useState<string[]>([]);

  useEffect(() => {
    const refresh = () => {
      runtime({ kind: "load" })
        .then((snapshot) => {
          setConfig(leaderConfigOf(snapshot));
          setRevision(snapshot.revision);
        })
        .catch(() => {});
    };
    refresh();
    // Picks up menus saved since the overlay last opened. Each activation
    // carries the snapshot and target path; the focus check stays as a backstop.
    const stop = listen<Activation | null | undefined>(ACTIVATE_EVENT, (event) => {
      const payload = event.payload;
      if (payload && typeof payload === "object" && "config" in payload) {
        setConfig({ ...defaultLeaderConfig(), ...payload.config, triggers: payload.config.triggers ?? [] });
        setRevision(payload.revision);
        setInitialPath(payload.path ?? []);
      } else {
        setInitialPath([]);
        refresh();
      }
    });
    window.addEventListener("focus", refresh);
    return () => {
      window.removeEventListener("focus", refresh);
      void stop.then((unlisten) => unlisten()).catch(() => {});
    };
  }, []);
  return <Overlay config={config} revision={revision} initialPath={initialPath} />;
}
