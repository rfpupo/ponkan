import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Copy, Minus, Square, X } from "lucide-react";
import { toast } from "sonner";
import ponkanIcon from "./ponkan-icon.png";

import type { Translate } from "./i18n";

type DevEnvironment = "production" | "sandbox" | "live";

export function TitleBar({ t }: { t: Translate }) {
  // Obtém a janela apenas no momento da interação: getCurrentWindow() lê
  // __TAURI_INTERNALS__.metadata, que pode ainda não estar injetado no primeiro
  // render (StrictMode/HMR). Avaliar no render causava um TypeError transitório.
  const appWindow = () => getCurrentWindow();
  const report = (error: unknown) => toast.error(String(error));
  const [maximized, setMaximized] = useState(false);
  const lastDown = useRef(0);
  // Indicador dev-only: em produção (ou se o comando não responder) nada é
  // renderizado; a interface instalada permanece idêntica.
  const [env, setEnv] = useState<DevEnvironment | null>(null);

  useEffect(() => {
    // Somente em builds de desenvolvimento: em produção o selo é eliminado da
    // build e nenhum comando extra é chamado.
    if (!import.meta.env.DEV) return;
    let cancelled = false;
    void invoke<string>("dev_environment")
      .then((value) => {
        if (!cancelled) setEnv(value as DevEnvironment);
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, []);

  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    try {
      const w = appWindow();
      const sync = () => {
        void w
          .isMaximized()
          .then((m) => {
            if (!cancelled) setMaximized(m);
          })
          .catch(() => {});
      };
      sync();
      void w
        .onResized(sync)
        .then((fn) => {
          if (cancelled) fn();
          else unlisten = fn;
        })
        .catch(() => {});
    } catch {
      // Bridge ainda não injetado; o estado sincroniza na próxima interação.
    }
    return () => {
      cancelled = true;
      unlisten?.();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const toggleMaximize = () => {
    const w = appWindow();
    void w
      .toggleMaximize()
      .then(() => w.isMaximized())
      .then(setMaximized)
      .catch(report);
  };

  return (
    <header className="ponkan-titlebar">
      <div
        className="ponkan-title-drag"
        onMouseDown={(event) => {
          if (event.button !== 0) return;
          const now = Date.now();
          // Duplo clique alterna maximizar/restaurar em qualquer estado.
          if (now - lastDown.current < 400) {
            lastDown.current = 0;
            event.preventDefault();
            toggleMaximize();
            return;
          }
          lastDown.current = now;
          event.preventDefault();
          // Maximizado: não inicia drag (o startDragging nativo restauraria a
          // janela no primeiro clique e conflitua com o duplo clique).
          if (!maximized) void appWindow().startDragging().catch(report);
        }}
      >
        <img src={ponkanIcon} alt="" draggable={false} />
        <span>pon//kan.</span>
        {import.meta.env.DEV && (env === "sandbox" || env === "live") && (
          <span
            className={env === "live" ? "ponkan-env-badge live" : "ponkan-env-badge"}
            role="status"
            title={t(
              env === "live"
                ? "Ambiente de desenvolvimento: live"
                : "Ambiente de desenvolvimento: sandbox",
            )}
            aria-label={t(
              env === "live"
                ? "Ambiente de desenvolvimento: live"
                : "Ambiente de desenvolvimento: sandbox",
            )}
          >
            {env === "live" ? "DEV LIVE" : "DEV SANDBOX"}
          </span>
        )}
      </div>
      <button
        type="button"
        className="title-control"
        aria-label={t("Minimizar")}
        title={t("Minimizar")}
        onClick={() => void appWindow().minimize().catch(report)}
      >
        <Minus size={17} />
      </button>
      <button
        type="button"
        className="title-control"
        aria-label={maximized ? t("Restaurar") : t("Maximizar")}
        title={maximized ? t("Restaurar") : t("Maximizar")}
        onClick={toggleMaximize}
      >
        {maximized ? <Copy size={15} /> : <Square size={15} />}
      </button>
      <button
        type="button"
        className="title-control title-close"
        aria-label={t("Fechar")}
        title={t("Fechar")}
        onClick={() => void appWindow().close().catch(report)}
      >
        <X size={17} />
      </button>
    </header>
  );
}
