import { useEffect, useMemo, useRef, useState } from "react";
import { Check, Clock, Copy, LoaderCircle, Moon, RefreshCw } from "lucide-react";
import { toast } from "sonner";
import { writeClipboard } from "../AppContextMenu";
import { Button } from "../components/ui/button";
import {
  Empty,
  EmptyContent,
  EmptyDescription,
  EmptyHeader,
  EmptyTitle,
} from "../components/ui/empty";
import { StoreItemCard } from "../components/store/StoreItemCard";
import { StoreItemDialog } from "../components/store/StoreItemDialog";
import type { Language, Translate } from "../i18n";
import type { StoreBalances, StoreErrorCode } from "../store/api";
import {
  CURRENCIES,
  formatRemaining,
  STORE_TABS,
  type StoreCurrency,
  type StoreOffer,
  type StoreTab,
} from "../store/meta";
import { useStoreData } from "../store/useStoreData";

type DevStoreFixtures = typeof import("../store/fixtures");

type Props = {
  t: Translate;
  language: Language;
};

/** real = conta conectada (padrão); synthetic = fixtures fictícias (dev). */
type StoreMode = "real" | "synthetic";

const BALANCE_ORDER: StoreCurrency[] = ["vp", "radianite", "kingdom"];

/** Mensagem de erro por código estável de StoreError (nunca dados inventados). */
function storeErrorMessage(code: StoreErrorCode, t: Translate): string {
  switch (code) {
    case "dev_blocked":
      return t("Consulta real desativada neste ambiente.");
    case "riot_client_closed":
      return t("Abra e entre no Riot Client");
    case "no_session":
      return `${t("Sessão indisponível")} — ${t("Abra e entre no Riot Client")}`;
    case "auth_failed":
      return t("Falha na autenticação");
    case "network":
      return t("Falha na comunicação com a Loja");
    default:
      return t("Resposta inesperada do serviço");
  }
}

/**
 * Página LOJA. Modo real (padrão): consulta única sob demanda via useStoreData,
 * saldos/Riot ID reais, contadores calculados localmente a partir de
 * fetchedAt + remainingSeconds. Modo sintético (explícito, dev): preserva a
 * interface fictícia original para desenho/validação visual.
 */
export function StorePage({ t, language }: Props) {
  const [mode, setMode] = useState<StoreMode>("real");
  const [tab, setTab] = useState<StoreTab>("daily");
  const [selected, setSelected] = useState<StoreOffer | null>(null);
  const [nightAvailable, setNightAvailable] = useState(true); // apenas sintético
  const [synthRefreshing, setSynthRefreshing] = useState(false);
  const [now, setNow] = useState(() => Date.now());
  const [copied, setCopied] = useState(false);
  const copyTimer = useRef<number | null>(null);
  // Fixtures fictícias existem SOMENTE em desenvolvimento (import dinâmico;
  // o Vite elimina o módulo e as strings do bundle de produção).
  const [devFx, setDevFx] = useState<DevStoreFixtures | null>(null);

  const synthetic = import.meta.env.DEV && mode === "synthetic";
  const real = useStoreData(language, t, !synthetic);
  const snapshot = real.snapshot;

  useEffect(() => {
    if (!import.meta.env.DEV) return;
    let alive = true;
    void import("../store/fixtures").then((m) => {
      if (alive) setDevFx(m);
    });
    return () => {
      alive = false;
    };
  }, []);

  // Relógio local dos contadores (não é polling da conta).
  useEffect(() => {
    const id = window.setInterval(() => setNow(Date.now()), 1000);
    return () => window.clearInterval(id);
  }, []);

  // Alvo sintético: ciclos fictícios originais (comportamento preservado).
  const synthTarget = useMemo(
    () => (synthetic && devFx ? devFx.renewalTarget(tab, nightAvailable) : null),
    [synthetic, devFx, tab, nightAvailable],
  );

  // Alvo real: fetchedAt + remainingSeconds da categoria no mesmo snapshot.
  const realTarget = useMemo(() => {
    if (!snapshot) return null;
    if (tab === "daily") return snapshot.fetchedAt + snapshot.daily.remainingSeconds * 1000;
    if (tab === "accessories")
      return snapshot.fetchedAt + snapshot.accessories.remainingSeconds * 1000;
    return snapshot.nightMarket.available && snapshot.nightMarket.remainingSeconds != null
      ? snapshot.fetchedAt + snapshot.nightMarket.remainingSeconds * 1000
      : null;
  }, [snapshot, tab]);

  const target = synthetic ? synthTarget : realTarget;
  const expired = !synthetic && target != null && now >= target;
  const countdown =
    target != null && !expired ? formatRemaining(target - now) : null;

  const offers = synthetic
    ? tab === "daily"
      ? (devFx?.DAILY_OFFERS ?? [])
      : tab === "accessories"
        ? (devFx?.ACCESSORY_OFFERS ?? [])
        : nightAvailable
          ? (devFx?.NIGHT_MARKET_OFFERS ?? [])
          : []
    : real.offers[tab];

  const nightUnavailable = synthetic
    ? !nightAvailable
    : snapshot != null && !snapshot.nightMarket.available;

  const refreshing = synthetic ? synthRefreshing : real.refreshing;
  const syntheticRiotId =
    synthetic && devFx ? `${devFx.STORE_RIOT_ID.name}#${devFx.STORE_RIOT_ID.tag}` : undefined;
  const riotId =
    !synthetic && snapshot
      ? `${snapshot.account.riotId.name}#${snapshot.account.riotId.tag}`
      : syntheticRiotId;
  // Riot ID completo (nome#tag) exibido no cabeçalho e copiado pelo botão.
  const headerRiotId = riotId ?? null;

  async function copyRiotId() {
    if (!headerRiotId) return;
    try {
      await writeClipboard(headerRiotId);
      setCopied(true);
      if (copyTimer.current) window.clearTimeout(copyTimer.current);
      copyTimer.current = window.setTimeout(() => setCopied(false), 1600);
    } catch {
      toast.error(t("Não foi possível copiar o texto."));
    }
  }

  // Limpa o timer do feedback de cópia ao desmontar.
  useEffect(
    () => () => {
      if (copyTimer.current) window.clearTimeout(copyTimer.current);
    },
    [],
  );

  async function refresh() {
    if (refreshing) return;
    if (synthetic) {
      setSynthRefreshing(true);
      window.setTimeout(() => {
        setSynthRefreshing(false);
        toast.success(t("Ofertas atualizadas"));
      }, 600);
      return;
    }
    const error = await real.refresh();
    if (error) toast.error(storeErrorMessage(error.code, t));
    else toast.success(t("Ofertas atualizadas"));
  }

  async function switchMode() {
    if (!import.meta.env.DEV) return;
    setSelected(null);
    if (mode === "real" && !devFx) {
      try {
        const m = await import("../store/fixtures");
        setDevFx(m);
      } catch {
        return;
      }
    }
    setMode((m) => (m === "real" ? "synthetic" : "real"));
  }

  const balances = synthetic
    ? (devFx?.STORE_BALANCES ?? [])
    : snapshot
      ? BALANCE_ORDER.map((currency) => ({ currency, amount: snapshot.balances[currency] }))
      : [];
  const syntheticBalances: StoreBalances | undefined = devFx
    ? {
        vp: devFx.balanceFor("vp"),
        radianite: devFx.balanceFor("radianite"),
        kingdom: devFx.balanceFor("kingdom"),
      }
    : undefined;

  return (
    <section className="ponkan-store">
      <header className="linear-header profiles-heading ponkan-store-header">
        <h1>{t("Loja").toLocaleUpperCase(language)}</h1>
        <div className="ponkan-store-account">
          {headerRiotId && (
            <span className="ponkan-store-id">
              <Button
                variant="ghost"
                size="icon-sm"
                className="ponkan-store-copy"
                aria-label={copied ? t("Copiado") : t("Copiar Riot ID")}
                title={copied ? t("Copiado") : t("Copiar Riot ID")}
                onClick={() => void copyRiotId()}
              >
                {copied ? <Check size={14} /> : <Copy size={14} />}
              </Button>
              <span
                className="ponkan-store-riot-id"
                title={synthetic ? t("Dados fictícios de desenvolvimento") : undefined}
              >
                {headerRiotId}
              </span>
            </span>
          )}
          {synthetic && import.meta.env.DEV && (
            <span className="ponkan-store-dev" title={t("Dados fictícios de desenvolvimento")}>
              DEV
            </span>
          )}
          <div className="ponkan-store-balances">
          {balances.map((b) => (
            <div
              key={b.currency}
              className="ponkan-store-balance"
              title={t(CURRENCIES[b.currency].nameKey)}
            >
              <img src={CURRENCIES[b.currency].icon} alt="" draggable={false} />
              <span>{b.amount.toLocaleString(language)}</span>
            </div>
          ))}
          <Button
            variant="ghost"
            size="icon-sm"
            className="ponkan-store-refresh"
            aria-label={refreshing ? t("Atualizando…") : t("Atualizar")}
            title={refreshing ? t("Atualizando…") : t("Atualizar")}
            onClick={() => void refresh()}
            disabled={refreshing}
          >
            <RefreshCw size={15} className={refreshing ? "ponkan-spin" : undefined} />
          </Button>
          </div>
        </div>
      </header>

      <div className="ponkan-store-tabs">
        <div className="ponkan-store-tablist" role="tablist" aria-label={t("Loja")}>
          {STORE_TABS.map((tb) => (
            <button
              key={tb.id}
              type="button"
              role="tab"
              aria-selected={tab === tb.id}
              className={`ponkan-store-tab${tab === tb.id ? " active" : ""}`}
              onClick={() => setTab(tb.id)}
            >
              {t(tb.labelKey)}
            </button>
          ))}
        </div>
        {countdown && (
          <div className="ponkan-store-countdown">
            <Clock size={13} aria-hidden="true" />
            <span className="ponkan-store-countdown-label">
              {t(tab === "nightmarket" ? "Termina em" : "Renova em")}
            </span>
            <span className="ponkan-store-countdown-value">{countdown}</span>
          </div>
        )}
        {expired && (
          <div className="ponkan-store-countdown">
            <Clock size={13} aria-hidden="true" />
            <span className="ponkan-store-countdown-label">{t("Dados expirados")}</span>
          </div>
        )}
      </div>

      <div className="ponkan-store-content">
        {!synthetic && real.status === "loading" ? (
          <div className="ponkan-store-loading" role="status">
            <LoaderCircle size={18} className="ponkan-spin" aria-hidden="true" />
            <span>{t("Carregando ofertas…")}</span>
          </div>
        ) : !synthetic && real.status === "error" ? (
          <Empty className="ponkan-store-empty">
            <EmptyHeader>
              <EmptyTitle>{t("Não foi possível carregar a Loja")}</EmptyTitle>
              <EmptyDescription>
                {storeErrorMessage(real.error?.code ?? "unexpected", t)}
              </EmptyDescription>
            </EmptyHeader>
            <EmptyContent>
              <Button
                variant="outline"
                onClick={() => void refresh()}
                disabled={refreshing}
              >
                <RefreshCw size={14} className={refreshing ? "ponkan-spin" : undefined} />
                {t("Tentar novamente")}
              </Button>
              {import.meta.env.DEV && real.error?.code === "dev_blocked" && (
                <Button variant="ghost" onClick={() => void switchMode()}>
                  {t("Modo sintético")}
                </Button>
              )}
            </EmptyContent>
          </Empty>
        ) : tab === "nightmarket" && nightUnavailable ? (
          <Empty className="ponkan-store-empty">
            <EmptyHeader>
              <Moon size={30} className="ponkan-store-empty-moon" aria-hidden="true" />
              <EmptyTitle>{t("Mercado Noturno indisponível")}</EmptyTitle>
              <EmptyDescription>
                {t("O Mercado Noturno não está disponível no momento.")}
              </EmptyDescription>
            </EmptyHeader>
          </Empty>
        ) : expired ? (
          <Empty className="ponkan-store-empty">
            <EmptyHeader>
              <Clock size={30} className="ponkan-store-empty-moon" aria-hidden="true" />
              <EmptyTitle>{t("Ofertas expiradas")}</EmptyTitle>
              <EmptyDescription>
                {t("Atualize para ver as ofertas atuais.")}
              </EmptyDescription>
            </EmptyHeader>
            <EmptyContent>
              <Button
                variant="outline"
                onClick={() => void refresh()}
                disabled={refreshing}
              >
                <RefreshCw size={14} className={refreshing ? "ponkan-spin" : undefined} />
                {t("Atualizar")}
              </Button>
            </EmptyContent>
          </Empty>
        ) : (
          <div className={`ponkan-store-grid ponkan-store-grid-${tab}`}>
            {offers.map((offer) => (
              <StoreItemCard
                key={offer.id}
                offer={offer}
                language={language}
                t={t}
                onOpen={setSelected}
                riotId={riotId}
              />
            ))}
          </div>
        )}
        {synthetic && tab === "nightmarket" && (
          <button
            type="button"
            className="ponkan-store-simulate"
            onClick={() => setNightAvailable((v) => !v)}
          >
            {t(nightAvailable ? "Simular indisponível" : "Simular disponível")}
          </button>
        )}
      </div>

      {synthetic && (
        <p className="ponkan-store-devnote">
          {t("Ofertas, preços, saldos e conta fictícios — dados de desenvolvimento.")}
        </p>
      )}
      {import.meta.env.DEV && (
        <button
          type="button"
          className="ponkan-store-simulate"
          onClick={() => void switchMode()}
        >
          {t(synthetic ? "Modo real" : "Modo sintético")}
        </button>
      )}

      <StoreItemDialog
        offer={selected}
        t={t}
        language={language}
        onClose={() => setSelected(null)}
        balances={!synthetic ? snapshot?.balances : syntheticBalances}
        riotId={riotId}
      />
    </section>
  );
}
