import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import NimbleMark from "../../app/NimbleMark";
import { menus, type AppleHeader, type AppleItem } from "./api";
import "./menus.css";

interface MenuItem {
  item: AppleItem;
  label: string;
  /** The shortcut macOS binds to the item, as the Apple menu shows it. */
  hint?: string;
  /** The keys in `aria-keyshortcuts` form. */
  keys?: string;
}

interface MenuGroup {
  title?: string;
  /** Puts Nimble's mark before the title. */
  mark?: boolean;
  items: MenuItem[];
}

const GROUPS: MenuGroup[] = [
  {
    items: [
      { item: "aboutThisMac", label: "About This Mac" },
      { item: "systemSettings", label: "System Settings…" },
      { item: "appStore", label: "App Store…" },
    ],
  },
  { items: [{ item: "forceQuit", label: "Force Quit…", hint: "⌥⌘⎋", keys: "Alt+Meta+Escape" }] },
  {
    items: [
      { item: "sleep", label: "Sleep" },
      { item: "restart", label: "Restart…" },
      { item: "shutDown", label: "Shut Down…" },
    ],
  },
  {
    items: [
      { item: "lockScreen", label: "Lock Screen", hint: "⌃⌘Q", keys: "Control+Meta+Q" },
      { item: "logOut", label: "Log Out…", hint: "⇧⌘Q", keys: "Shift+Meta+Q" },
    ],
  },
  {
    title: "Nimble",
    mark: true,
    items: [
      { item: "nimbleSettings", label: "Nimble Settings…" },
      { item: "recoverWindows", label: "Recover windows" },
      { item: "showMenuBar", label: "Show menu bar" },
    ],
  },
];

/** The Apple menu's actions. Nimble cannot host the real menu, so each row runs the same action. */
export function ApplePanel({ onRun }: { onRun: (item: AppleItem) => void }) {
  const [header, setHeader] = useState<AppleHeader | null>(null);
  const list = useRef<HTMLDivElement>(null);

  useEffect(() => {
    let disposed = false;
    // The model is a nicety: the panel works without it.
    menus({ kind: "appleHeader" }).then((value) => { if (!disposed) setHeader(value); }).catch(() => {});
    return () => { disposed = true; };
  }, []);

  // Focus starts on the first item, so the keyboard reaches the panel as soon as it opens.
  useEffect(() => {
    list.current?.querySelector<HTMLButtonElement>("[role=menuitem]")?.focus({ preventScroll: true });
  }, []);

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    const items = Array.from(list.current?.querySelectorAll<HTMLButtonElement>("[role=menuitem]") ?? []);
    const index = items.findIndex((row) => row === document.activeElement);
    let next: number | null = null;
    if (event.key === "ArrowDown" || (event.key === "Tab" && !event.shiftKey)) next = (index + 1) % items.length;
    else if (event.key === "ArrowUp" || (event.key === "Tab" && event.shiftKey)) next = (index - 1 + items.length) % items.length;
    else if (event.key === "Home") next = 0;
    else if (event.key === "End") next = items.length - 1;
    if (next === null || items.length === 0) return;
    event.preventDefault();
    items[next].focus();
  };

  return (
    <div className="bar-apple-panel">
      <div className="bar-apple-header">
        <span className="bar-apple-mark" aria-hidden="true">
          <svg className="i" viewBox="0 0 16 16">
            <rect x="3" y="3.5" width="10" height="7" rx="1.2" />
            <path d="M1.5 12.5h13" />
          </svg>
        </span>
        <div>
          <div className="bar-apple-model">{header?.model ?? "This Mac"}</div>
          {header?.version && <div className="bar-apple-version">macOS {header.version}</div>}
        </div>
      </div>
      <div ref={list} role="menu" aria-label="Apple menu" className="bar-apple-menu" onKeyDown={onKeyDown}>
        {GROUPS.map((group, index) => (
          <div key={index} role="group" aria-label={group.title} className="bar-apple-group">
            {group.title && (
              <div className="bar-apple-label" aria-hidden="true">
                {group.mark && <NimbleMark size={12} />}
                {group.title}
              </div>
            )}
            {group.items.map(({ item, label, hint, keys }) => (
              <button key={item} type="button" role="menuitem" className="bar-apple-item"
                aria-keyshortcuts={keys} onClick={() => onRun(item)}>
                <span>{label}</span>
                {hint && <span className="bar-apple-hint" aria-hidden="true">{hint}</span>}
              </button>
            ))}
          </div>
        ))}
      </div>
    </div>
  );
}
