// Hook de dados da Loja REAL (sob demanda, sem polling).
//
// Contrato: o backend Rust expõe invoke('store_snapshot', { force }) e devolve
// StoreSnapshot (ver src/store/api.ts — fundação congelada). api.ts exporta
// fetchStoreSnapshot() sem parâmetro force; como o contrato exige force=false
// na abertura e force=true na atualização manual, este hook chama invoke
// diretamente com o mesmo mapeamento de erro de api.ts (StoreError + códigos
// estáveis). api.ts permanece intacto.
//
// - Uma consulta ao montar (force=false); refresh manual com force=true.
// - Metadados resolvidos no frontend: localCosmetic → resolveCosmetic →
//   fallbackMeta (rótulo neutro traduzido; nunca inventa nome/arte).
// - Guarda de concorrência: contador de geração + flag de desmonte ignoram
//   respostas obsoletas/fora de ordem; refreshing bloqueia cliques duplicados.
// - Troca de idioma re-resolve metadados reaproveitando o snapshot (sem
//   reconsultar a conta). Contadores regressivos ficam no StorePage.
import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { Language, Translate } from "../i18n";
import {
  StoreError,
  type RawOffer,
  type StoreErrorCode,
  type StoreSnapshot,
} from "./api";
import {
  fallbackMeta,
  localCosmetic,
  resolveCosmetic,
  type CatalogLang,
} from "./catalog";
import type { StoreOffer, StoreTab } from "./meta";

export type StoreDataStatus = "loading" | "ready" | "error";

export interface StoreData {
  status: StoreDataStatus;
  /** Última falha (na abertura vira estado de erro; no refresh vira toast). */
  error: StoreError | null;
  snapshot: StoreSnapshot | null;
  /** Ofertas resolvidas por aba (mesmo snapshot para todas as abas). */
  offers: Record<StoreTab, StoreOffer[]>;
  refreshing: boolean;
  /** Atualização manual (force=true). Retorna o erro, ou null em sucesso. */
  refresh: () => Promise<StoreError | null>;
}

const CODES: StoreErrorCode[] = [
  "dev_blocked",
  "riot_client_closed",
  "no_session",
  "auth_failed",
  "network",
  "unexpected",
];

/** Mesmo mapeamento de erro de api.ts (que não exporta toStoreError). */
function toStoreError(e: unknown): StoreError {
  if (e instanceof StoreError) return e;
  const msg = typeof e === "string" ? e : e instanceof Error ? e.message : String(e);
  const code = CODES.find((c) => msg.includes(c)) ?? "unexpected";
  return new StoreError(code);
}

async function fetchSnapshot(force: boolean): Promise<StoreSnapshot> {
  try {
    return await invoke<StoreSnapshot>("store_snapshot", { force });
  } catch (e) {
    throw toStoreError(e);
  }
}

function catalogLang(language: Language): CatalogLang {
  return language === "en-US" ? "en" : language === "es-ES" ? "es" : "pt";
}

const EMPTY_OFFERS: Record<StoreTab, StoreOffer[]> = {
  daily: [],
  accessories: [],
  nightmarket: [],
};

/** Resolve uma categoria: local → fonte pública → fallback neutro. */
async function resolveOffers(
  raw: RawOffer[],
  lang: CatalogLang,
  unknownLabel: string,
): Promise<StoreOffer[]> {
  return Promise.all(
    raw.map(async (offer) => {
      const meta =
        localCosmetic(offer.itemUuid) ??
        (await resolveCosmetic(offer.itemUuid, offer.kind, lang)) ??
        fallbackMeta(offer.itemUuid, offer.kind, {
          pt: unknownLabel,
          en: unknownLabel,
          es: unknownLabel,
        });
      return {
        id: offer.offerId,
        meta,
        currency: offer.currency,
        price: offer.price,
        originalPrice: offer.originalPrice,
        discount: offer.discount,
      };
    }),
  );
}

async function resolveAll(
  snapshot: StoreSnapshot,
  lang: CatalogLang,
  unknownLabel: string,
): Promise<Record<StoreTab, StoreOffer[]>> {
  const [daily, accessories, nightmarket] = await Promise.all([
    resolveOffers(snapshot.daily.offers, lang, unknownLabel),
    resolveOffers(snapshot.accessories.offers, lang, unknownLabel),
    resolveOffers(snapshot.nightMarket.offers, lang, unknownLabel),
  ]);
  return { daily, accessories, nightmarket };
}

/**
 * Dados da Loja real. `enabled=false` (modo sintético) não consulta nada.
 * O idioma ativo é lido via ref para que a resolução use sempre o idioma
 * corrente sem recriar a consulta.
 */
export function useStoreData(
  language: Language,
  t: Translate,
  enabled: boolean,
): StoreData {
  const [state, setState] = useState<{
    status: StoreDataStatus;
    error: StoreError | null;
    snapshot: StoreSnapshot | null;
    offers: Record<StoreTab, StoreOffer[]>;
    refreshing: boolean;
  }>({
    status: "loading",
    error: null,
    snapshot: null,
    offers: EMPTY_OFFERS,
    refreshing: false,
  });

  const aliveRef = useRef(true);
  const genRef = useRef(0);
  const langRef = useRef(language);
  langRef.current = language;
  const tRef = useRef(t);
  tRef.current = t;
  const stateRef = useRef(state);
  stateRef.current = state;

  const load = useCallback(async (force: boolean): Promise<StoreError | null> => {
    const gen = ++genRef.current;
    const current = stateRef.current;
    if (force && current.snapshot) {
      // Atualização manual: mantém os dados visíveis enquanto consulta.
      setState((prev) => ({ ...prev, refreshing: true }));
    } else {
      setState({
        status: "loading",
        error: null,
        snapshot: null,
        offers: EMPTY_OFFERS,
        refreshing: force,
      });
    }
    try {
      const snapshot = await fetchSnapshot(force);
      if (!aliveRef.current || gen !== genRef.current) return null;
      const offers = await resolveAll(
        snapshot,
        catalogLang(langRef.current),
        tRef.current("Item desconhecido"),
      );
      if (!aliveRef.current || gen !== genRef.current) return null;
      setState({ status: "ready", error: null, snapshot, offers, refreshing: false });
      return null;
    } catch (e) {
      const error = toStoreError(e);
      // Resposta obsoleta/fora de ordem ou pós-desmonte: ignora em silêncio.
      if (!aliveRef.current || gen !== genRef.current) return null;
      setState((prev) => ({
        ...prev,
        error,
        // Com snapshot válido, a falha de refresh não derruba a vitrine.
        status: prev.snapshot ? prev.status : "error",
        refreshing: false,
      }));
      return error;
    }
  }, []);

  // Consulta única ao montar/ativar o modo real (force=false usa o cache do
  // backend). Sem polling; o cleanup marca desmonte e invalida a geração.
  useEffect(() => {
    if (!enabled) return;
    aliveRef.current = true;
    void load(false);
    return () => {
      aliveRef.current = false;
      genRef.current++;
    };
  }, [enabled, load]);

  // Troca de idioma: re-resolve metadados sobre o MESMO snapshot (itens
  // locais já têm pt/en/es; remotos usam o cache por idioma). Não reconsulta
  // a conta e não interfere numa atualização em curso (mesma geração).
  useEffect(() => {
    if (!enabled) return;
    const { snapshot, status } = stateRef.current;
    if (!snapshot || status !== "ready") return;
    const gen = genRef.current;
    void resolveAll(
      snapshot,
      catalogLang(language),
      t("Item desconhecido"),
    ).then((offers) => {
      if (!aliveRef.current || gen !== genRef.current) return;
      setState((prev) =>
        prev.snapshot === snapshot ? { ...prev, offers } : prev,
      );
    });
    // t/language mudam juntos; snapshot/status são lidos via ref.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [language, enabled]);

  const refresh = useCallback(() => load(true), [load]);

  return { ...state, refresh };
}
