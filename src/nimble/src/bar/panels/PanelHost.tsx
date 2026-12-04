import { useId, useLayoutEffect, useRef } from "react";
import type { BarLayout, BarPanel, BarPanelId } from "../api";
import { ApplePanel } from "../menus/ApplePanel";
import type { AppleItem } from "../menus/api";
import { SystemPanel } from "../system/SystemPanel";
import { Overview } from "./Overview";
import "./panels.css";

interface ContentProps {
  panel: BarPanel;
  displayId: string;
  onSwitch: (name: string) => void;
  onApple: (item: AppleItem) => void;
}

const panels: Record<BarPanelId, {
  title: string;
  subtitle?: string;
  /** The content draws its own header, so the panel only names itself for assistive technology. */
  headless?: boolean;
  content: (props: ContentProps) => React.ReactNode;
}> = {
  apple: {
    title: "Apple menu",
    headless: true,
    content: ({ onApple }) => <ApplePanel onRun={onApple} />,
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
};

/** Anchors the registered detail to the control's owning wing, band or rail. */
export function PanelHost({ panel, displayId, layout, trigger, onSwitch, onApple }: ContentProps & {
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

  const isSystem = panel.id === "system";
  useLayoutEffect(() => {
    if (isSystem) title.current?.focus({ preventScroll: true });
  }, [isSystem]);

  const className = isSystem ? "bar-panel bar-panel-system" : panel.id === "apple" ? "bar-panel bar-panel-apple" : "bar-panel";
  return (
    <section ref={element} className={className} role="dialog" style={{ width, maxHeight: height }}
      aria-labelledby={entry.headless ? undefined : titleId} aria-label={entry.headless ? entry.title : undefined}>
      {!entry.headless && (
        <header className="bar-panel-header">
          <h2 ref={title} id={titleId} className="bar-panel-title" tabIndex={isSystem ? -1 : undefined}>{entry.title}</h2>
          {entry.subtitle && <span>{entry.subtitle}</span>}
        </header>
      )}
      {entry.content({ panel, displayId, onSwitch, onApple })}
    </section>
  );
}
