import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";
import { runtime } from "../runtime/api";
import type { Platform } from "../runtime/types";
import { HIGHLIGHT_STATE_EVENT, highlight } from "./api";
import { normalise, type HighlightState } from "./highlight";
import Mark from "./Mark";

/** A state from the backend with its settings made safe to draw. */
function usable(state: HighlightState): HighlightState {
  return { ...state, settings: normalise(state.settings) };
}

/**
 * One display's overlay window: draws the mark around the focused window
 * when it is on this display. The window is see-through and ignores the
 * pointer; the backend keeps it above the focused window.
 */
export default function HighlightWindow() {
  const [platform, setPlatform] = useState<Platform>("macos");
  const [state, setState] = useState<HighlightState | null>(null);

  useEffect(() => {
    document.documentElement.classList.add("highlight-window");
    return () => document.documentElement.classList.remove("highlight-window");
  }, []);

  useEffect(() => {
    runtime({ kind: "platform" }).then(setPlatform).catch(() => {});
  }, []);

  useEffect(() => {
    let live = false;
    highlight({ kind: "state" })
      .then((loaded) => {
        if (!live) setState(usable(loaded));
      })
      .catch(() => {});
    const stop = listen<HighlightState>(HIGHLIGHT_STATE_EVENT, (event) => {
      live = true;
      setState(usable(event.payload));
    });
    return () => {
      void stop.then((unlisten) => unlisten()).catch(() => {});
    };
  }, []);

  const shown = state && state.visible && state.rect && state.settings.enabled;
  return (
    <div className="hl-surface">
      {shown && state.rect && (
        <Mark
          settings={state.settings}
          rect={state.rect}
          deskColor={state.deskColor}
          signal={state.signal}
          platform={platform}
          solid={state.solid}
          dim={state.dim}
          serial={state.serial}
        />
      )}
    </div>
  );
}
