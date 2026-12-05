import { createContext, useContext } from "react";

export const OpenAppRulesContext = createContext<(() => void) | null>(null);

export function useOpenAppRules() {
  return useContext(OpenAppRulesContext);
}
