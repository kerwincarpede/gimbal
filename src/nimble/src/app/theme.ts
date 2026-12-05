import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export type Theme = "system" | "light" | "dark";

export const THEME_EVENT = "appearance://theme";

export function theme(): Promise<Theme> {
  return invoke<Theme>("theme");
}

export function setTheme(next: Theme): Promise<Theme> {
  return invoke<Theme>("set_theme", { theme: next });
}

export function showTheme(next: Theme, root: HTMLElement = document.documentElement) {
  if (next === "system") delete root.dataset.theme;
  else root.dataset.theme = next;
}

export function followTheme(): () => void {
  theme().then(showTheme).catch(() => {});
  const stop = listen<Theme>(THEME_EVENT, (event) => showTheme(event.payload));
  return () => void stop.then((unlisten) => unlisten()).catch(() => {});
}
