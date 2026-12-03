import { Fragment, useEffect, useId, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { Icon, type IconName } from "./icons";

interface MenuItem {
  label: string;
  icon?: IconName;
  disabled?: boolean;
  danger?: boolean;
  separatorBefore?: boolean;
  onSelect: () => void;
}

interface Props {
  label: string;
  children?: ReactNode;
  className?: string;
  align?: "start" | "end";
  disabled?: boolean;
  items: MenuItem[];
}

/** A button that opens an anchored list of actions. */
export default function Menu({ label, children = label, className = "btn", align = "start", disabled, items }: Props) {
  const [open, setOpen] = useState(false);
  const menuId = useId();
  const root = useRef<HTMLDivElement>(null);
  const trigger = useRef<HTMLButtonElement>(null);
  const popup = useRef<HTMLDivElement>(null);
  const initialFocus = useRef<"first" | "last">("first");

  const enabledItems = () => [...(popup.current?.querySelectorAll<HTMLButtonElement>('[role="menuitem"]:enabled') ?? [])];
  const close = () => {
    trigger.current?.focus();
    setOpen(false);
  };

  useEffect(() => {
    if (!open) return;
    const choices = enabledItems();
    const first = initialFocus.current === "first" ? choices[0] : choices[choices.length - 1];
    (first ?? popup.current)?.focus();

    const outside = (event: PointerEvent) => {
      if (event.target instanceof Node && !root.current?.contains(event.target)) setOpen(false);
    };
    document.addEventListener("pointerdown", outside);
    return () => document.removeEventListener("pointerdown", outside);
  }, [open]);

  const onKeyDown = (event: KeyboardEvent) => {
    if (event.key === "Escape" && open) {
      event.preventDefault();
      event.stopPropagation();
      close();
      return;
    }
    if (event.key === "Tab" && open) {
      // Let the browser continue tabbing from the trigger in either direction.
      close();
      return;
    }
    if (!["ArrowUp", "ArrowDown", "Home", "End"].includes(event.key)) return;
    if (!open) {
      if (event.key !== "ArrowUp" && event.key !== "ArrowDown") return;
      event.preventDefault();
      initialFocus.current = event.key === "ArrowUp" ? "last" : "first";
      setOpen(true);
      return;
    }
    event.preventDefault();
    const choices = enabledItems();
    if (!choices.length) return;
    const index = choices.indexOf(document.activeElement as HTMLButtonElement);
    if (event.key === "Home") choices[0].focus();
    else if (event.key === "End") choices[choices.length - 1]?.focus();
    else if (event.key === "ArrowUp") choices[index <= 0 ? choices.length - 1 : index - 1].focus();
    else choices[(index + 1) % choices.length].focus();
  };

  return (
    <div ref={root} className="menu" onKeyDown={onKeyDown} onBlur={(event) => {
      if (event.relatedTarget && !event.currentTarget.contains(event.relatedTarget)) setOpen(false);
    }}>
      <button ref={trigger} type="button" className={className} disabled={disabled} aria-label={label}
        aria-haspopup="menu" aria-expanded={open} aria-controls={open ? menuId : undefined}
        onClick={() => {
          initialFocus.current = "first";
          setOpen(!open);
        }}>{children}</button>
      {open && (
        <div ref={popup} className={`pop menu-${align}`} id={menuId} role="menu" aria-label={label} tabIndex={-1}>
          {items.map((item) => (
            <Fragment key={item.label}>
              {item.separatorBefore && <hr role="separator" />}
              <button type="button" role="menuitem" tabIndex={-1} disabled={disabled || item.disabled}
                className={item.danger ? "danger" : undefined} onClick={() => {
                  close();
                  item.onSelect();
                }}>
                {item.icon && <Icon name={item.icon} />}
                {item.label}
              </button>
            </Fragment>
          ))}
        </div>
      )}
    </div>
  );
}
