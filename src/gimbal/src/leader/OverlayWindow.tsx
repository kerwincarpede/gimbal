import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";
import { runtime } from "../runtime/api";
import { ACTIVATE_EVENT } from "./api";
import Overlay from "./Overlay";
import { leaderConfigOf } from "./config";
import { defaultLeaderConfig, type LeaderConfig } from "./types";

/** The overlay window: reads the saved menus, then shows the overlay. */
export default function OverlayWindow() {
  const [config, setConfig] = useState<LeaderConfig>(defaultLeaderConfig());
  useEffect(() => {
    const refresh = () => {
      runtime({ kind: "load" })
        .then((snapshot) => setConfig(leaderConfigOf(snapshot)))
        .catch(() => {});
    };
    refresh();
    // Picks up menus saved since the overlay last opened. Each activation
    // reloads, since the overlay can open without the window taking focus;
    // the focus check stays as a backstop.
    const stop = listen(ACTIVATE_EVENT, refresh);
    window.addEventListener("focus", refresh);
    return () => {
      window.removeEventListener("focus", refresh);
      void stop.then((unlisten) => unlisten()).catch(() => {});
    };
  }, []);
  return <Overlay config={config} />;
}
