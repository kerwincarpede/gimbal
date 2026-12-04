import { useId, useLayoutEffect, useRef } from "react";
import type { BarLayout, BarPanel, BarPanelId } from "../api";
import { Overview } from "./Overview";
import "./panels.css";

interface ContentProps {
  panel: BarPanel;
  displayId: string;
  onSwitch: (name: string) => void;
}

const panels: Record<BarPanelId, { title: string; content: (props: ContentProps) => React.ReactNode }> = {
  overview: {
    title: "Workspaces overview",
    content: ({ panel, displayId, onSwitch }) => <Overview data={panel.overview} displayId={displayId} onSwitch={onSwitch} />,
  },
};

/** Anchors the registered detail to the control's owning wing, band or rail. */
export function PanelHost({ panel, displayId, layout, trigger, onSwitch }: ContentProps & {
  layout: BarLayout;
  trigger: HTMLButtonElement | null;
}) {
  const titleId = useId();
  const element = useRef<HTMLElement>(null);
  const entry = panels[panel.id];
  const { width, height, inset, lastStart } = panel;

  useLayoutEffect(() => {
    const host = element.current;
    const bar = host?.closest(".workspace-bar");
    if (!host || !bar) return;
    const bounds = bar.getBoundingClientRect();
    const owner = trigger?.closest("[data-panel-owner]") ?? bar;
    const anchor = (layout === "wings" ? owner : trigger ?? owner).getBoundingClientRect();
    const rail = layout === "rail-left" || layout === "rail-right";
    const centre = anchor.left + anchor.width / 2 - bounds.left;
    const offset = rail ? anchor.top - bounds.top : centre - width / 2;
    const start = Math.max(inset, Math.min(lastStart, offset));
    host.style.setProperty("--panel-start", `${start}px`);
    const pivot = rail ? anchor.top + anchor.height / 2 - bounds.top : centre;
    host.style.setProperty("--panel-pivot", `${Math.max(0, Math.min(rail ? height : width, pivot - start))}px`);
  }, [trigger, layout, width, height, inset, lastStart]);

  return (
    <section ref={element} className="bar-panel" role="dialog" aria-labelledby={titleId} style={{ width, maxHeight: height }}>
      <h2 id={titleId} className="bar-panel-title">{entry.title}</h2>
      {entry.content({ panel, displayId, onSwitch })}
    </section>
  );
}
