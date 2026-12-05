import { createContext, type RefObject } from "react";

export const PanelTitleContext = createContext<{
  id: string;
  ref: RefObject<HTMLHeadingElement | null>;
  focusable: boolean;
} | null>(null);
