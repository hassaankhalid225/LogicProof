import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App, type Theme } from "./App";
import { negotiateLocale } from "./i18n";
import "./styles/tokens.css";
import "./styles/base.css";
import "./styles/ui.css";
import "./styles/followups.css";

const root = document.getElementById("root");
if (root === null) {
  throw new Error("missing #root element");
}

const prefersDark = window.matchMedia("(prefers-color-scheme: dark)").matches;
const initialTheme: Theme = prefersDark ? "dark" : "light";

createRoot(root).render(
  <StrictMode>
    <App initialLocale={negotiateLocale(navigator.languages)} initialTheme={initialTheme} />
  </StrictMode>,
);
