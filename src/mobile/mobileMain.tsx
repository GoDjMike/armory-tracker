import React from "react";
import ReactDOM from "react-dom/client";
import "../index.css";
import { MobileApp } from "./MobileApp";

// Register offline-first Service Worker relative to current /s/<slug>/ path
if ("serviceWorker" in navigator) {
  window.addEventListener("load", () => {
    navigator.serviceWorker.register("./mobile-sw.js").catch(() => {
      // Non-fatal on restricted origins
    });
  });
}

ReactDOM.createRoot(document.getElementById("mobile-root") as HTMLElement).render(
  <React.StrictMode>
    <MobileApp />
  </React.StrictMode>
);
