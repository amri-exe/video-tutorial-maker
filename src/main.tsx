import { StrictMode } from "react";
import { createRoot } from "react-dom/client";

import { App } from "./app/App";
import { PilotStatusWindow } from "./features/pilot/PilotStatusWindow";
import { SettingsProvider } from "./features/settings/SettingsContext";
import "./i18n";
import "./index.css";

// Jendela kecil bilah status pilot memuat halaman yang sama dengan `?view=pilot-status`.
const isPilotStatus = new URLSearchParams(window.location.search).get("view") === "pilot-status";

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    {isPilotStatus ? (
      <SettingsProvider>
        <PilotStatusWindow />
      </SettingsProvider>
    ) : (
      <App />
    )}
  </StrictMode>,
);
