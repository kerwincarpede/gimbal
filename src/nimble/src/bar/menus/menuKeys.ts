import type { KeyboardEvent } from "react";

/** Every kind of menu item that can take focus. */
const ITEMS = "[role^=menuitem]:not(:disabled)";

/** The items that can take focus, in order. */
export function menuItems(list: HTMLElement | null): HTMLButtonElement[] {
  return Array.from(list?.querySelectorAll<HTMLButtonElement>(ITEMS) ?? []);
}

/** Puts focus on the first item, so the keyboard reaches a panel as soon as it opens. */
export function focusFirstItem(list: HTMLElement | null) {
  menuItems(list)[0]?.focus({ preventScroll: true });
}

/** Moves focus between a menu's items with the arrows, Tab, Home and End, wrapping at the ends. */
export function moveMenuFocus(list: HTMLElement | null, event: KeyboardEvent<HTMLElement>) {
  const items = menuItems(list);
  if (items.length === 0) return;
  const index = items.findIndex((row) => row === document.activeElement);
  let next: number | null = null;
  if (event.key === "ArrowDown" || (event.key === "Tab" && !event.shiftKey)) next = (index + 1) % items.length;
  else if (event.key === "ArrowUp" || (event.key === "Tab" && event.shiftKey)) next = (index - 1 + items.length) % items.length;
  else if (event.key === "Home") next = 0;
  else if (event.key === "End") next = items.length - 1;
  if (next === null) return;
  event.preventDefault();
  items[next].focus();
}
