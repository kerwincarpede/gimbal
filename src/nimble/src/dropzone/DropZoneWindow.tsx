import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";
import { reducedMotion } from "../app/motion";
import "./dropzone.css";

/** Sent to each drop-zone window with what to draw. Mirrors `ZoneState` in src-tauri/src/dropzone.rs. */
export const DROPZONE_STATE_EVENT = "dropzone://state";

export interface DropZoneState {
  label?: string;
  /** The zone, relative to this display; null when there is none here. */
  rect: { x: number; y: number; width: number; height: number } | null;
  swap: boolean;
}

/** This overlay window's label, from its address; null in an older or test page. */
function ownLabel(): string | null {
  return new URLSearchParams(window.location.search).get("label");
}

/**
 * One display's drop-zone overlay: a translucent, rounded accent zone over
 * the part of a tile a dropped window would fill. The window is see-through
 * and ignores the pointer; the backend keeps it above the target tile and
 * below the dragged window.
 */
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
      // Every overlay hears every overlay's state: keep only this window's.
      if (label && event.payload.label && event.payload.label !== label) return;
      live = true;
      setState(event.payload);
    });
    // The zone may have been sent before this page was listening: ask for it.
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
        // Keyed by place, so a zone that moves to another tile fades in again.
        key={`${rect.x},${rect.y},${rect.width},${rect.height}`}
        data-testid="dropzone"
        data-kind={state.swap ? "swap" : "insert"}
        className={reducedMotion() ? "dz-zone dz-still" : "dz-zone"}
        style={{ left: rect.x, top: rect.y, width: rect.width, height: rect.height }}
      />
    </div>
  );
}
