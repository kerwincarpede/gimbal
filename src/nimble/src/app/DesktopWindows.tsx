import "@fontsource-variable/instrument-sans/wdth.css";
import "@fontsource/ibm-plex-mono/400.css";
import "@fontsource/ibm-plex-mono/500.css";
import "@fontsource/ibm-plex-mono/600.css";
import App from "../App";
import OverlayWindow from "../leader/OverlayWindow";
import HighlightWindow from "../focus/HighlightWindow";
import DropZoneWindow from "../dropzone/DropZoneWindow";
import { followTheme } from "./theme";

followTheme();

/** The main window and the overlays that follow its theme. */
export default function DesktopWindows({ which }: { which: string | null }) {
  if (which === "overlay") return <OverlayWindow />;
  if (which === "highlight") return <HighlightWindow />;
  if (which === "dropzone") return <DropZoneWindow />;
  return <App />;
}
