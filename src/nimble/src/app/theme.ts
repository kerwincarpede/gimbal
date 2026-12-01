import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

/** Which colours Nimble uses. Mirrors `Theme` in src-tauri/src/appearance.rs. */
export type Theme = "system" | "light" | "dark";

/** Sent to every window when the theme changes. Mirrors `THEME_EVENT` in src-tauri/src/appearance.rs. */
export const THEME_EVENT = "appearance://theme";

/** The saved theme. */
export function theme(): Promise<Theme> {
  return invoke<Theme>("theme");
}

/** Saves the theme and switches every window to it. Resolves to the theme saved. */
export function setTheme(next: Theme): Promise<Theme> {
  return invoke<Theme>("set_theme", { theme: next });
}

/**
 * Shows `next` on this page: Light and Dark force App.css's tokens with
 * `data-theme`; System leaves them to `prefers-color-scheme`.
 */
export function showTheme(next: Theme, root: HTMLElement = document.documentElement) {
  if (next === "system") delete root.dataset.theme;
  else root.dataset.theme = next;
}

/** Shows the saved theme on this page and follows it as it changes. Returns a function that stops following. */
export function followTheme(): () => void {
  theme().then(showTheme).catch(() => {});
  const stop = listen<Theme>(THEME_EVENT, (event) => showTheme(event.payload));
  return () => void stop.then((unlisten) => unlisten()).catch(() => {});
}
