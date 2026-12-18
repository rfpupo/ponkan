import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";

document.documentElement.classList.add("dark");
ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode><App /></React.StrictMode>,
);

// Anotações visuais exclusivas do ambiente dev (Agentation). O import dinâmico
// atrás de import.meta.env.DEV é eliminado pelo Vite na build pública, então a
// ferramenta não entra no bundle nem no instalador distribuído. Sem endpoint ou
// webhook: nada de MCP/servidor externo — as anotações ficam em localStorage e a
// cópia estruturada (markdown) é local. O toggle de anotações e os atalhos de
// teclado vêm da própria toolbar; o Hot Reload do Vite é preservado.
if (import.meta.env.DEV) {
  void import("agentation").then(({ Agentation }) => {
    const host = document.createElement("div");
    host.id = "ponkan-dev-annotations";
    document.body.appendChild(host);
    ReactDOM.createRoot(host).render(<Agentation appName="pon//kan." />);
  });
}
