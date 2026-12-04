import { useId, useLayoutEffect, useRef } from "react";
import type { BarFrontApp, BarLayout, BarPanel, BarPanelId } from "../api";
import { AiUsagePanel } from "../ai-usage/AiUsagePanel";
import { DevicePanel } from "../device/DevicePanel";
import type { AppRequest } from "../menus/api";
import { FrontAppPanel } from "../menus/FrontAppPanel";
import { SystemPanel } from "../system/SystemPanel";
import { Overview } from "./Overview";
import "./panels.css";

interface ContentProps {
  panel: BarPanel;
  displayId: string;
  onSwitch: (name: string) => void;
  /** The app in front and the Workspace showing here, for the front app panel. */
  front: { app: BarFrontApp | null; workspace: string | null; onRun: (request: AppRequest) => void };
}

const panels: Record<BarPanelId, {
  title: string;
  subtitle?: string;
  /** The content draws its own header, so the panel only names itself for assistive technology. */
  headless?: boolean;
  content: (props: ContentProps) => React.ReactNode;
}> = {
  frontApp: {
    title: "Front app",
    headless: true,
    content: ({ front }) => front.app && <FrontAppPanel app={front.app} workspace={front.workspace} onRun={front.onRun} />,
  },
  overview: {
    title: "Workspaces overview",
    content: ({ panel, displayId, onSwitch }) => <Overview data={panel.overview} displayId={displayId} onSwitch={onSwitch} />,
  },
  system: {
    title: "System",
    subtitle: "Every 2 s · last minute",
    content: () => <SystemPanel />,
  },
  aiUsage: {
    title: "AI usage",
    subtitle: "From your script's file",
    content: () => <AiUsagePanel />,
  },
  device: {
    title: "Device",
    content: () => <DevicePanel />,
  },
};

/** Anchors the registered detail to the control's owning wing, band or rail. */
export function PanelHost({ panel, displayId, layout, trigger, onSwitch, front }: ContentProps & {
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
    const anchor = (layout === "wings" ? owner : trigger ?? owner).getBoundingClientRect();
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

  const isSystem = panel.id === "system";
  // The Device panel keeps focus on the control that opened it.
  const takesFocus = panel.id !== "overview" && panel.id !== "device";
  useLayoutEffect(() => {
    if (takesFocus) title.current?.focus({ preventScroll: true });
  }, [takesFocus]);

  const className = isSystem ? "bar-panel bar-panel-system"
    : panel.id === "aiUsage" ? "bar-panel bar-panel-ai"
    : panel.id === "frontApp" ? "bar-panel bar-panel-front" : "bar-panel";
  return (
    <section ref={element} className={className} role="dialog" style={{ width, maxHeight: height }}
      aria-labelledby={entry.headless ? undefined : titleId} aria-label={entry.headless ? entry.title : undefined}>
      {!entry.headless && (
        <header className={panel.id === "device" ? "visually-hidden" : "bar-panel-header"}>
          <h2 ref={title} id={titleId} className="bar-panel-title" tabIndex={takesFocus ? -1 : undefined}>{entry.title}</h2>
          {entry.subtitle && <span>{entry.subtitle}</span>}
        </header>
      )}
      {entry.content({ panel, displayId, onSwitch, front })}
    </section>
  );
}
