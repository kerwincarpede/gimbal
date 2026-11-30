import { createContext, useContext } from "react";

/** The sections of the Settings dialog. */
export type SettingsSection = "general" | "leaderMenu" | "permissions" | "configuration" | "updates";

export const OpenSettingsContext = createContext<(section?: SettingsSection) => void>(() => {});

/** Opens the Settings dialog, at a section when given. */
export function useOpenSettings() {
  return useContext(OpenSettingsContext);
}
