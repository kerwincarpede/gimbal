import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";
import { runtime } from "../runtime/api";
import type { Platform } from "../runtime/types";
import { HIGHLIGHT_STATE_EVENT, highlight } from "./api";
import { normalise, type HighlightState } from "./highlight";
import Mark, { Dim } from "./Mark";

function ownLabel(): string | null {
  return new URLSearchParams(window.location.search).get("label");
}

function usable(state: HighlightState): HighlightState {
  return { ...state, settings: normalise(state.settings) };
}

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
    const label = ownLabel();
    const stop = listen<HighlightState>(HIGHLIGHT_STATE_EVENT, (event) => {
      if (label && event.payload.label && event.payload.label !== label) return;
      live = true;
      setState(usable(event.payload));
    });
    return () => {
      void stop.then((unlisten) => unlisten()).catch(() => {});
    };
  }, []);

  const on = !!state && state.visible && state.settings.enabled;
  if (on && state.fill != null) {
    return (
      <div className="hl-surface">
        <Mark
          settings={state.settings}
          rect={{ x: 0, y: 0, width: 0, height: 0 }}
          fill={state.fill}
          deskColor={state.deskColor}
          signal={state.signal}
          platform={platform}
          serial={state.serial}
          moving
        />
      </div>
    );
  }
  return (
    <div className="hl-surface">
      {on && state.dim && <Dim settings={state.settings} rect={state.rect} platform={platform} />}
      {on && state.mark !== false && state.rect && (
        <Mark
          settings={state.settings}
          rect={state.rect}
          deskColor={state.deskColor}
          signal={state.signal}
          platform={platform}
          solid={state.solid}
          serial={state.serial}
          moving={state.moving}
        />
      )}
    </div>
  );
}
