import React from "react";
import ReactDOM from "react-dom/client";
import "@fontsource/inter/400.css";
import "@fontsource/inter/500.css";
import "@fontsource/inter/600.css";
import "@fontsource/inter/700.css";
import "./styles.css";
import App from "./App";
import { windowLabel } from "./lib/tauri";

// Set the window marker before the first paint so the control window never
// flashes transparent and the overlays never flash an opaque background.
const label = windowLabel();
document.documentElement.dataset.window = label;
document.title =
  label === "overlay"
    ? "Echo Notes Overlay"
    : label === "screen-overlay"
      ? "Screen Assist"
      : "Echo Notes";

const container = document.getElementById("root");
if (!container) throw new Error("Root element #root is missing from index.html");

ReactDOM.createRoot(container).render(
  <React.StrictMode>
    <App label={label} />
  </React.StrictMode>,
);
