import { createContext, useContext } from "react";

/** Opens App rules on the Workspaces page, or null where nothing can. */
export const OpenAppRulesContext = createContext<(() => void) | null>(null);

/** Opens App rules on the Workspaces page, where the app provides a way. */
export function useOpenAppRules() {
  return useContext(OpenAppRulesContext);
}
