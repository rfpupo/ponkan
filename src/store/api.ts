// Contrato interno da Loja (modo real) entre o backend Rust e a interface.
// O backend centraliza sessão/consultas Riot e devolve apenas o necessário à
// interface; os metadados públicos são resolvidos no frontend (catalog.ts).
// Somente leitura, sob demanda — nenhum polling/consulta em segundo plano.
import { invoke } from "@tauri-apps/api/core";
import type { CosmeticKind } from "./cosmetics";
import type { StoreCurrency } from "./meta";

export interface StoreAccount {
  riotId: { name: string; tag: string };
  /** Rótulo de região exibível (ex.: "BR"). */
  region: string;
  /** Shard técnico (ex.: "na", "eu", "br"). */
  shard: string;
}

export interface StoreBalances {
  vp: number;
  radianite: number;
  kingdom: number;
}

/** Oferta normalizada pelo backend (identificadores reais + preço/prazo). */
export interface RawOffer {
  offerId: string;
  itemUuid: string;
  kind: CosmeticKind;
  currency: StoreCurrency;
  price: number;
  originalPrice?: number;
  /** Percentual inteiro de desconto (Mercado Noturno). */
  discount?: number;
}

export interface StorePanel {
  offers: RawOffer[];
  /** Segundos até a renovação real da categoria. */
  remainingSeconds: number;
}

export interface NightMarketPanel {
  /** Disponibilidade real do evento (indisponível ≠ falha de consulta). */
  available: boolean;
  offers: RawOffer[];
  remainingSeconds: number | null;
}

export interface StoreSnapshot {
  account: StoreAccount;
  balances: StoreBalances;
  daily: StorePanel;
  accessories: StorePanel;
  nightMarket: NightMarketPanel;
  /** Epoch ms da consulta (para invalidação/expiração). */
  fetchedAt: number;
}

export type StoreErrorCode =
  | "dev_blocked"
  | "riot_client_closed"
  | "no_session"
  | "auth_failed"
  | "network"
  | "unexpected";

export class StoreError extends Error {
  constructor(public code: StoreErrorCode) {
    super(code);
    this.name = "StoreError";
  }
}

const CODES: StoreErrorCode[] = [
  "dev_blocked",
  "riot_client_closed",
  "no_session",
  "auth_failed",
  "network",
  "unexpected",
];

function toStoreError(e: unknown): StoreError {
  const msg = typeof e === "string" ? e : e instanceof Error ? e.message : String(e);
  const code = CODES.find((c) => msg.includes(c)) ?? "unexpected";
  return new StoreError(code);
}

/** Consulta a Loja real. Lança StoreError com código estável em falha. */
export async function fetchStoreSnapshot(force = false): Promise<StoreSnapshot> {
  try {
    return await invoke<StoreSnapshot>("store_snapshot", { force });
  } catch (e) {
    throw toStoreError(e);
  }
}
