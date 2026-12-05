import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";
import { reducedMotion } from "../app/motion";
import "./dropzone.css";

export const DROPZONE_STATE_EVENT = "dropzone://state";

export interface DropZoneState {
  label?: string;
  rect: { x: number; y: number; width: number; height: number } | null;
  swap: boolean;
}

function ownLabel(): string | null {
  return new URLSearchParams(window.location.search).get("label");
}

export default function DropZoneWindow() {
  const [state, setState] = useState<DropZoneState | null>(null);

  useEffect(() => {
    document.documentElement.classList.add("dropzone-window");
    return () => document.documentElement.classList.remove("dropzone-window");
  }, []);

  useEffect(() => {
    const label = ownLabel();
    let live = false;
    const stop = listen<DropZoneState>(DROPZONE_STATE_EVENT, (event) => {
      if (label && event.payload.label && event.payload.label !== label) return;
      live = true;
      setState(event.payload);
    });
    invoke<DropZoneState>("dropzone_state", { label: label ?? "" })
      .then((current) => {
        if (!live) setState(current);
      })
      .catch(() => {});
    return () => {
      void stop.then((unlisten) => unlisten()).catch(() => {});
    };
  }, []);

  const rect = state?.rect;
  if (!rect) return <div className="dz-surface" />;
  return (
    <div className="dz-surface">
      <div
        key={`${rect.x},${rect.y},${rect.width},${rect.height}`}
        data-testid="dropzone"
        data-kind={state.swap ? "swap" : "insert"}
        className={reducedMotion() ? "dz-zone dz-still" : "dz-zone"}
        style={{ left: rect.x, top: rect.y, width: rect.width, height: rect.height }}
      />
    </div>
  );
}
