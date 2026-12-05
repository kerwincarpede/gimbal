import { useId, useLayoutEffect, useRef } from "react";
import type { BarLayout, BarPanel, BarPanelId } from "../api";
import { AiUsagePanel } from "../ai-usage/AiUsagePanel";
import { BatteryPanel, ClockPanel, VolumePanel } from "../device/DevicePanel";
import { CpuPanel, MemoryPanel } from "../system/SystemPanel";
import { Overview } from "./Overview";
import { movePanelFromLast, rememberPanel } from "../barMotion";
import "./panels.css";

interface ContentProps {
  panel: BarPanel;
  displayId: string;
  onSwitch: (name: string) => void;
}

const panels: Record<BarPanelId, { title: string; subtitle?: string; content: (props: ContentProps) => React.ReactNode }> = {
  overview: {
    title: "Workspaces overview",
    content: ({ panel, displayId, onSwitch }) => <Overview data={panel.overview} displayId={displayId} onSwitch={onSwitch} />,
  },
  cpu: {
    title: "CPU",
    subtitle: "Every 2 s · last minute",
    content: () => <CpuPanel />,
  },
  memory: {
    title: "Memory",
    subtitle: "Every 2 s",
    content: () => <MemoryPanel />,
  },
  aiUsage: {
    title: "AI usage",
    content: () => <AiUsagePanel />,
  },
  battery: {
    title: "Battery",
    content: () => <BatteryPanel />,
  },
  volume: {
    title: "Volume",
    content: () => <VolumePanel />,
  },
  clock: {
    title: "Clock",
    content: () => <ClockPanel />,
  },
};

/** Panels whose controls keep focus on the reading or move it themselves. */
const keepsFocus = new Set<BarPanelId>(["overview", "volume", "clock", "battery"]);

/** Anchors the registered detail to the control's owning wing, band or rail. */
export function PanelHost({ panel, displayId, layout, trigger, onSwitch }: ContentProps & {
  layout: BarLayout;
  trigger: HTMLButtonElement | null;
}) {
  const titleId = useId();
  const element = useRef<HTMLElement>(null);
  const title = useRef<HTMLHeadingElement>(null);
  const entry = panels[panel.id];
  const { width, height, inset, lastStart } = panel;

  useLayoutEffect(() => {
    const host = element.current;
    const bar = host?.closest(".workspace-bar");
    if (!host || !bar) return;
    const bounds = bar.getBoundingClientRect();
    const owner = trigger?.closest("[data-panel-owner]") ?? bar.querySelector(".centre-wing") ?? bar;
    // In capsules a panel grows from the capsule that holds its reading.
    const capsule = trigger?.closest(".bar-cap");
    const anchor = (layout === "capsules" ? capsule ?? owner : trigger ?? owner).getBoundingClientRect();
    const rail = layout === "rail-left" || layout === "rail-right";
    // A click during the grow-out still anchors to the control's resting
    // position. Only the half's horizontal translation is temporary.
    const half = layout === "centre-wing" ? trigger?.closest(".centre-wing-half") : null;
    const transform = half ? getComputedStyle(half).transform : "";
    const shift = transform && transform !== "none" ? new DOMMatrixReadOnly(transform).m41 : 0;
    const centre = anchor.left + anchor.width / 2 - bounds.left - shift;
    const offset = rail ? anchor.top - bounds.top : centre - width / 2;
    const start = Math.max(inset, Math.min(lastStart, offset));
    host.style.setProperty("--panel-start", `${start}px`);
    const pivot = rail ? anchor.top + anchor.height / 2 - bounds.top : centre;
    host.style.setProperty("--panel-pivot", `${Math.max(0, Math.min(rail ? height : width, pivot - start))}px`);
  }, [trigger, layout, width, height, inset, lastStart]);

  const isSystem = panel.id === "cpu" || panel.id === "memory";
  const takesFocus = !keepsFocus.has(panel.id);
  // In capsules, a panel that replaces another moves across from it, and
  // leaves its place for the next one when it goes.
  useLayoutEffect(() => {
    const host = element.current;
    const bar = host?.closest<HTMLElement>(".workspace-bar");
    if (!host || !bar || layout !== "capsules") return;
    const style = getComputedStyle(bar);
    const speed = Number.parseFloat(style.getPropertyValue("--motion-speed")) || 1.5;
    const bounce = Number.parseFloat(style.getPropertyValue("--motion-bounce")) || 0;
    movePanelFromLast(host, speed, bounce);
    return () => rememberPanel(host);
  }, [layout]);

  useLayoutEffect(() => {
    if (takesFocus) title.current?.focus({ preventScroll: true });
  }, [takesFocus]);

  const className = isSystem ? "bar-panel bar-panel-system" : panel.id === "aiUsage" ? "bar-panel bar-panel-ai" : "bar-panel";
  return (
    <section ref={element} className={className} role="dialog" aria-labelledby={titleId} style={{ width, maxHeight: height }}>
      <header className="bar-panel-header">
        <h2 ref={title} id={titleId} className="bar-panel-title" tabIndex={takesFocus ? -1 : undefined}>{entry.title}</h2>
        {entry.subtitle && <span>{entry.subtitle}</span>}
      </header>
      {entry.content({ panel, displayId, onSwitch })}
    </section>
  );
}
