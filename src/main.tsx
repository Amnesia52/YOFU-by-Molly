import { StrictMode, type ReactNode } from "react";
import { createRoot } from "react-dom/client";
import "./index.css";
import App from "./App";
import OrbOverlay from "./components/app/OrbOverlay";
import PanelShell from "./components/app/PanelShell";
import { I18nProvider } from "./i18n/I18nProvider";
import { readLang } from "./i18n/lang";

readLang();

function Root({ children }: { children: ReactNode }) {
  return (
    <StrictMode>
      <I18nProvider>{children}</I18nProvider>
    </StrictMode>
  );
}

async function boot() {
  let label = "";
  try {
    const { getCurrentWindow } = await import("@tauri-apps/api/window");
    label = getCurrentWindow().label;
  } catch {
    label = new URLSearchParams(window.location.search).get("mode") ?? "main";
  }

  if (label === "orb" || label === "orb-mode") {
    const clear = (el: HTMLElement | null) => {
      if (!el) return;
      el.style.setProperty("background", "transparent", "important");
      el.style.setProperty("background-color", "transparent", "important");
    };
    clear(document.documentElement);
    clear(document.body);
    clear(document.getElementById("root"));
    createRoot(document.getElementById("root")!).render(
      <Root>
        <OrbOverlay />
      </Root>,
    );
    return;
  }

  if (label === "panel") {
    document.documentElement.style.background = "#06041a";
    document.body.style.background = "#06041a";
    createRoot(document.getElementById("root")!).render(
      <Root>
        <PanelShell />
      </Root>,
    );
    return;
  }

  createRoot(document.getElementById("root")!).render(
    <Root>
      <App />
    </Root>,
  );
}

void boot();
