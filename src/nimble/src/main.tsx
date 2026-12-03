import React from "react";
import ReactDOM from "react-dom/client";
import "@fontsource-variable/instrument-sans/wdth.css";
import "@fontsource/ibm-plex-mono/400.css";
import "@fontsource/ibm-plex-mono/500.css";
import "@fontsource/ibm-plex-mono/600.css";
import "./App.css";
import App from "./App";
import OverlayWindow from "./leader/OverlayWindow";
import HighlightWindow from "./focus/HighlightWindow";
import DropZoneWindow from "./dropzone/DropZoneWindow";
import { followTheme } from "./app/theme";

// The leader overlay loads the same page with `?window=overlay`, and each
// display's focus highlight with `?window=highlight` and its drop zone with
// `?window=dropzone`.
const which = new URLSearchParams(window.location.search).get("window");

// Both windows show the saved theme and switch when it changes.
followTheme();

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    {which === "overlay" ? <OverlayWindow /> : which === "highlight" ? <HighlightWindow /> : which === "dropzone" ? <DropZoneWindow /> : <App />}
  </React.StrictMode>,
);
