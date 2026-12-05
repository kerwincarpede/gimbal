import { createContext, useContext } from "react";

export type ToastKind = "ok" | "warn" | "info";

export const ToastContext = createContext<(text: string, kind?: ToastKind) => void>(() => {});

export function useToast() {
  return useContext(ToastContext);
}
