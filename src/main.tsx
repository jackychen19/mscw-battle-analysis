import React from "react";
import ReactDOM from "react-dom/client";
import "@fontsource/nunito/600.css";
import "@fontsource/nunito/700.css";
import "@fontsource/nunito/800.css";
import "@fontsource/nunito/900.css";
import "./styles/tokens.css";
import "./styles/panel.css";
import "./styles/calibrate.css";
import "./styles/history.css";
import App from "./App";
import { Calibrate } from "./calibrate/Calibrate";
import { History } from "./history/History";
import { inTauri, windowLabel } from "./api";

document.documentElement.classList.toggle("in-tauri", inTauri);

void windowLabel().then((label) => {
  document.documentElement.classList.toggle("calibrate", label === "calibrate");
  document.documentElement.classList.toggle("history-window", label === "history");
  const page = label === "calibrate" ? <Calibrate /> : label === "history" ? <History /> : <App />;
  ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(<React.StrictMode>{page}</React.StrictMode>);
});
