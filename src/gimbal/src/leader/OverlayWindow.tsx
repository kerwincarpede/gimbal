import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";
import { runtime } from "../runtime/api";
import { ACTIVATE_EVENT } from "./api";
import Overlay from "./Overlay";
import { leaderConfigOf } from "./config";
import { defaultLeaderConfig, type Activation, type LeaderConfig } from "./types";

interface MenuSnapshot {
  config: LeaderConfig;
  revision?: string;
  path: string[];
  activation: number;
}

/** The overlay window: reads the saved menus, then shows the overlay. */
export default function OverlayWindow() {
  const [menu, setMenu] = useState<MenuSnapshot>(() => ({
    config: defaultLeaderConfig(),
    path: [],
    activation: 0,
  }));

  useEffect(() => {
    let latest = 0;
    let activation = 0;
    let hasActivationSnapshot = false;
    const refresh = () => {
      if (hasActivationSnapshot) return;
      const request = ++latest;
      const activationAtRequest = activation;
      runtime({ kind: "load" })
        .then((snapshot) => {
          if (request === latest) {
            setMenu({ config: leaderConfigOf(snapshot), revision: snapshot.revision, path: [], activation: activationAtRequest });
          }
        })
        .catch(() => {});
    };
    const stop = listen<Activation | null | undefined>(ACTIVATE_EVENT, (event) => {
      const payload = event.payload;
      activation += 1;
      hasActivationSnapshot = !!payload && typeof payload === "object" && "config" in payload;
      if (hasActivationSnapshot && payload) {
        latest += 1;
        setMenu({
          config: { ...defaultLeaderConfig(), ...payload.config, triggers: payload.config.triggers ?? [] },
          revision: payload.revision,
          path: payload.path ?? [],
          activation,
        });
      } else {
        refresh();
      }
    });
    refresh();
    window.addEventListener("focus", refresh);
    return () => {
      latest += 1;
      window.removeEventListener("focus", refresh);
      void stop.then((unlisten) => unlisten()).catch(() => {});
    };
  }, []);
  return <Overlay key={menu.activation} config={menu.config} revision={menu.revision} initialPath={menu.path} />;
}
