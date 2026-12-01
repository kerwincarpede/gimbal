import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";
import { runtime } from "../runtime/api";
import type { Platform } from "../runtime/types";
import { ACTIVATE_EVENT, MENU_SETTINGS_EVENT, leader as request } from "./api";
import { DEFAULT_MENU_SETTINGS, type MenuSettings } from "./menuSettings";
import Overlay from "./Overlay";
import { newLeader, type Activation, type Leader } from "./types";

interface MenuSnapshot {
  leader: Leader;
  revision?: string;
  path: string[];
  activation: number;
}

/** Settings from the backend, or the defaults when it sends something else. */
function usable(settings: MenuSettings | null | undefined): MenuSettings {
  return settings && typeof settings === "object" ? { ...DEFAULT_MENU_SETTINGS, ...settings } : DEFAULT_MENU_SETTINGS;
}

/** The overlay window: shows the leader the backend opened, or the first saved one. */
export default function OverlayWindow() {
  const [platform, setPlatform] = useState<Platform>("macos");
  const [menu, setMenu] = useState<MenuSnapshot>(() => ({ leader: newLeader("Leader"), path: [], activation: 0 }));
  const [settings, setSettings] = useState<MenuSettings>(DEFAULT_MENU_SETTINGS);

  useEffect(() => {
    runtime({ kind: "platform" }).then(setPlatform).catch(() => {});
  }, []);

  // The window is see-through so the glass behind the panel shows.
  useEffect(() => {
    document.documentElement.classList.add("overlay-window");
    return () => document.documentElement.classList.remove("overlay-window");
  }, []);

  useEffect(() => {
    request({ kind: "menuSettings" }).then((loaded) => setSettings(usable(loaded))).catch(() => {});
    const stop = listen<MenuSettings>(MENU_SETTINGS_EVENT, (event) => setSettings(usable(event.payload)));
    return () => {
      void stop.then((unlisten) => unlisten()).catch(() => {});
    };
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
  return <Overlay key={menu.activation} leader={menu.leader} platform={platform} revision={menu.revision} initialPath={menu.path} settings={settings} />;
}
