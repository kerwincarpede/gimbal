import type { MouseEventHandler } from "react";
import "./menus.css";

/** The Apple menu's entry in the bar. It stays an icon on every display. */
export function AppleWidget({ expanded, onClick }: { expanded: boolean; onClick: MouseEventHandler<HTMLButtonElement> }) {
  return (
    <button type="button" className="bar-slot bar-apple" aria-label="Apple menu" title="Apple menu"
      aria-haspopup="dialog" aria-expanded={expanded} data-panel-trigger onClick={onClick}>
      <svg className="bar-apple-logo" viewBox="0 0 16 16" aria-hidden="true">
        <path d="M11.2 8.5c0-1.4 1.1-2 1.2-2.1-.7-1-1.7-1.1-2-1.1-.9-.1-1.7.5-2.1.5-.4 0-1.1-.5-1.8-.5-.9 0-1.8.6-2.3 1.4-1 1.7-.3 4.2.7 5.6.5.7 1 1.4 1.8 1.4.7 0 1-.5 1.9-.5s1.1.5 1.9.5c.8 0 1.3-.7 1.8-1.4.6-.8.8-1.5.8-1.6 0 0-1.6-.6-1.6-2.2z" />
        <path d="M9.6 3.6c.4-.5.7-1.2.6-1.8-.6 0-1.3.4-1.7.9-.4.4-.7 1.1-.6 1.7.6.1 1.3-.3 1.7-.8z" />
      </svg>
    </button>
  );
}
