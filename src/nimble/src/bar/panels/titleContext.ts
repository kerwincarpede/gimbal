import { createContext, type RefObject } from "react";

/** The open panel's title, so its heading takes focus and names the dialog. */
export const PanelTitleContext = createContext<{
  id: string;
  ref: RefObject<HTMLHeadingElement | null>;
  focusable: boolean;
} | null>(null);
