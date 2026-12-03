import React from "react";
import ReactDOM from "react-dom/client";
import "./App.css";
import WindowRoot from "./app/WindowRoot";

const which = new URLSearchParams(window.location.search).get("window");

// The bar uses a black surface in either system appearance.
if (which === "bar") {
  document.documentElement.classList.add("workspace-bar-window");
  document.documentElement.dataset.theme = "dark";
}

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <WindowRoot which={which} />
  </React.StrictMode>,
);
