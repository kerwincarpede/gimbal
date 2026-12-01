import React from "react";
import ReactDOM from "react-dom/client";
import "@fontsource-variable/instrument-sans/wdth.css";
import "@fontsource/ibm-plex-mono/400.css";
import "@fontsource/ibm-plex-mono/500.css";
import "@fontsource/ibm-plex-mono/600.css";
import "./App.css";
import App from "./App";
import OverlayWindow from "./leader/OverlayWindow";
import { followTheme } from "./app/theme";

// The overlay window loads the same page with `?window=overlay`.
const overlay = new URLSearchParams(window.location.search).get("window") === "overlay";

// Both windows show the saved theme and switch when it changes.
followTheme();

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    {overlay ? <OverlayWindow /> : <App />}
  </React.StrictMode>,
);
