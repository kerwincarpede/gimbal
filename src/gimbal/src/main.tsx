import React from "react";
import ReactDOM from "react-dom/client";
import "@fontsource-variable/instrument-sans";
import App from "./App";
import OverlayWindow from "./leader/OverlayWindow";

// The overlay window loads the same page with `?window=overlay`.
const overlay = new URLSearchParams(window.location.search).get("window") === "overlay";

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    {overlay ? <OverlayWindow /> : <App />}
  </React.StrictMode>,
);
