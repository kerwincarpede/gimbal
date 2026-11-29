import { createContext, useContext } from "react";

export type ToastKind = "ok" | "warn" | "info";

export const ToastContext = createContext<(text: string, kind?: ToastKind) => void>(() => {});

/** Shows a short confirmation at the bottom of the window. */
export function useToast() {
  return useContext(ToastContext);
}
