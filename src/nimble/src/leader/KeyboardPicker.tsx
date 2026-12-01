import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import { Icon } from "../app/icons";
import { PLATFORM_NAMES, type Platform } from "../runtime/types";
import { KEYBOARDS, type Keyboard } from "./layout";

/** A chip naming the map's keyboard that opens a menu of the keyboards this platform offers. */
export default function KeyboardPicker({ platform, keyboard, onChange }: { platform: Platform; keyboard: Keyboard; onChange: (keyboard: Keyboard) => void }) {
  const [open, setOpen] = useState(false);
  const wrap = useRef<HTMLDivElement>(null);
  const chip = useRef<HTMLButtonElement>(null);
  const choices = KEYBOARDS[platform];
  const current = choices.find(({ id }) => id === keyboard) ?? choices[choices.length - 1];

  useEffect(() => {
    if (!open) return;
    wrap.current?.querySelector<HTMLElement>('[aria-checked="true"]')?.focus();
    const away = (event: Event) => {
      if (!(event.target instanceof Node && wrap.current?.contains(event.target))) setOpen(false);
    };
    document.addEventListener("pointerdown", away);
    return () => document.removeEventListener("pointerdown", away);
  }, [open]);

  const close = () => {
    setOpen(false);
    chip.current?.focus();
  };

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    if (event.key === "Escape") {
      event.stopPropagation();
      close();
      return;
    }
    if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
    event.preventDefault();
    const items = [...(wrap.current?.querySelectorAll<HTMLElement>('[role="menuitemradio"]') ?? [])];
    const at = items.indexOf(document.activeElement as HTMLElement);
    const step = event.key === "ArrowDown" ? 1 : -1;
    items[(at + step + items.length) % items.length]?.focus();
  };

  return (
    <div className="kb-pick" ref={wrap}>
      <button ref={chip} type="button" className="chip" aria-haspopup="menu" aria-expanded={open} aria-label={`Keyboard: ${current.name}`} onClick={() => setOpen(!open)}>
        <Icon name="key" />
        <span className="chip-t">{current.short ?? current.name}</span>
        <Icon name="chev" className="chev" />
      </button>
      {open && (
        <div className="pop kb-pop" role="menu" aria-label="Keyboard" onKeyDown={onKeyDown}>
          <p className="pop-h">Keyboards for {PLATFORM_NAMES[platform]}</p>
          {choices.map(({ id, name, about }) => (
            <button
              key={id}
              type="button"
              role="menuitemradio"
              aria-checked={id === current.id}
              className="opt"
              onClick={() => {
                onChange(id);
                close();
              }}
            >
              <span>
                <b>{name}</b>
                <small>{about}</small>
              </span>
              <Icon name="check" className="kb-tick" />
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
