import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "./styles/fonts.css";
import "./styles/tokens.css";
import { App } from "./App";
import { PluginWindow } from "./components/PluginWindow";

const isPluginWindow =
  Boolean((window as Window & { __OXIDE_PLUGIN__?: unknown }).__OXIDE_PLUGIN__) ||
  new URLSearchParams(window.location.search).has("plugin");

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    {isPluginWindow ? <PluginWindow /> : <App />}
  </StrictMode>,
);
