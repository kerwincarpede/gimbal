import { useContext, type ReactNode } from "react";
import { PanelTitleContext } from "./titleContext";

/** The studio's compact header: title and muted subtitle on the left, a chip or action on the right. */
export function PanelHeader({ title, subtitle, children, hidden = false }: { title: string; subtitle?: ReactNode; children?: ReactNode; hidden?: boolean }) {
  const heading = useContext(PanelTitleContext);
  return (
    <header className="bar-panel-header" data-hidden={hidden || undefined}>
      <div>
        <h2 ref={heading?.ref} id={heading?.id} className="bar-panel-title" tabIndex={heading?.focusable ? -1 : undefined}>{title}</h2>
        {subtitle && <p className="bar-panel-subtitle">{subtitle}</p>}
      </div>
      {children}
    </header>
  );
}

/** The small refresh glyph the studio uses on its buttons and chips. */
export function RefreshGlyph() {
  return (
    <svg className="bar-glyph" viewBox="0 0 16 16" aria-hidden="true">
      <path d="M13.4 8.2A5.4 5.4 0 1 1 11.8 4.2" /><path d="M12.4 1.6v2.9H9.5" />
    </svg>
  );
}
