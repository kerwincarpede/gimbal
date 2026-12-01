import { useEffect, useId, useRef, type KeyboardEvent, type ReactNode } from "react";
import { Icon } from "./icons";

interface Props {
  /** The heading, also the dialog's accessible name. */
  title: ReactNode;
  eyebrow?: ReactNode;
  onClose: () => void;
  children: ReactNode;
  footer?: ReactNode;
  /** Extra class on the panel, such as `set` for Settings. */
  className?: string;
  /** Rows between the head and the body, such as step tabs. */
  below?: ReactNode;
  top?: boolean;
  /** Whether a click outside closes it. Defaults to true. */
  scrimCloses?: boolean;
}

const FOCUSABLE = 'button:not([disabled]), [href], input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])';

/**
 * A modal over a scrim. It traps focus, closes with Esc, the close button or
 * a click outside (unless `scrimCloses` is false), and gives focus back to
 * where it was.
 */
export default function Dialog({ title, eyebrow, onClose, children, footer, className = "", below, top, scrimCloses = true }: Props) {
  const panel = useRef<HTMLDivElement>(null);
  // Each dialog's own, since one can open over another.
  const titleId = useId();
  const close = useRef(onClose);
  useEffect(() => {
    close.current = onClose;
  });

  useEffect(() => {
    const before = document.activeElement as HTMLElement | null;
    const first = panel.current?.querySelector<HTMLElement>("[autofocus], [data-autofocus]") ?? panel.current?.querySelector<HTMLElement>(FOCUSABLE);
    (first ?? panel.current)?.focus();
    return () => before?.focus?.();
  }, []);

  const onKeyDown = (event: KeyboardEvent) => {
    if (event.key === "Escape") {
      event.stopPropagation();
      close.current();
      return;
    }
    if (event.key !== "Tab" || !panel.current) return;
    const items = [...panel.current.querySelectorAll<HTMLElement>(FOCUSABLE)].filter((el) => !el.closest("[hidden]"));
    if (!items.length) return;
    const first = items[0];
    const last = items[items.length - 1];
    if (event.shiftKey && document.activeElement === first) {
      event.preventDefault();
      last.focus();
    } else if (!event.shiftKey && document.activeElement === last) {
      event.preventDefault();
      first.focus();
    }
  };

  return (
    <div className={`dlg-layer${top ? " top" : ""}`} onKeyDown={onKeyDown}>
      <div className="dlg-scrim" data-testid="scrim" onClick={() => {
        if (scrimCloses) close.current();
      }} />
      <div ref={panel} className={`dlg ${className}`.trim()} role="dialog" aria-modal="true" aria-labelledby={titleId} tabIndex={-1}>
        <header className="dlg-head">
          <div>
            {eyebrow && <p className="eyebrow">{eyebrow}</p>}
            <h2 id={titleId}>{title}</h2>
          </div>
          <button type="button" className="icon-btn" aria-label="Close" onClick={() => close.current()}>
            <Icon name="x" />
          </button>
        </header>
        {below}
        {children}
        {footer && <footer className="dlg-foot">{footer}</footer>}
      </div>
    </div>
  );
}
