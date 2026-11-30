import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";
import { runtime } from "../runtime/api";
import type { Platform } from "../runtime/types";
import { ACTIVATE_EVENT, leader as request } from "./api";
import Overlay from "./Overlay";
import { newLeader, type Activation, type Leader } from "./types";

interface MenuSnapshot {
  leader: Leader;
  revision?: string;
  path: string[];
  activation: number;
}

/** The overlay window: shows the leader the backend opened, or the first saved one. */
export default function OverlayWindow() {
  const [platform, setPlatform] = useState<Platform>("macos");
  const [menu, setMenu] = useState<MenuSnapshot>(() => ({ leader: newLeader("Leader"), path: [], activation: 0 }));

  useEffect(() => {
    runtime({ kind: "platform" }).then(setPlatform).catch(() => {});
  }, []);

  useEffect(() => {
    let latest = 0;
    let activation = 0;
    let fromActivation = false;
    const refresh = () => {
      if (fromActivation) return;
      const asked = ++latest;
      const at = activation;
      request({ kind: "load" })
        .then((loaded) => {
          const first = loaded.config.leaders[0];
          if (asked === latest && first) setMenu({ leader: first, revision: loaded.revision, path: [], activation: at });
        })
        .catch(() => {});
    };
    const stop = listen<Activation | null | undefined>(ACTIVATE_EVENT, (event) => {
      const payload = event.payload;
      activation += 1;
      fromActivation = !!payload && typeof payload === "object" && "leader" in payload;
      if (fromActivation && payload) {
        latest += 1;
        setMenu({ leader: payload.leader, revision: payload.revision, path: payload.path ?? [], activation });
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
  return <Overlay key={menu.activation} leader={menu.leader} platform={platform} revision={menu.revision} initialPath={menu.path} />;
}
