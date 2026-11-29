import { useEffect, useState } from "react";
import { runtime } from "../runtime/api";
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
    // Picks up menus saved since the overlay last opened.
    window.addEventListener("focus", refresh);
    return () => window.removeEventListener("focus", refresh);
  }, []);
  return <Overlay config={config} />;
}
