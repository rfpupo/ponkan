// ---------------------------------------------------------------------------
// LOJA — dados de DESENVOLVIMENTO (ambiente dev).
//
// Estes dados NÃO representam a conta real do jogador nem a loja oficial do
// VALORANT. São usados apenas para desenhar e validar a interface da Loja.
// Nenhuma consulta à Riot, autenticação, leitura de credenciais ou compra é
// feita aqui. Saldos, preços, descontos, Riot ID, disponibilidade e datas de
// renovação são FICTÍCIOS (dev).
//
// Os metadados dos cosméticos (nomes localizados, raridade, coleção, variantes,
// níveis e vídeos) são públicos e reais, vindos de valorant-api.com — ver
// src/store/cosmetics.ts. Acessórios não recebem raridade: a fonte não
// classifica buddies, sprays, cards e títulos em tiers de skin.
//
// Assets (ícones de moeda/raridade e imagens oficiais) provenientes de
// valorant-api.com (media.valorant-api.com), espelho comunitário da mídia
// oficial da Riot Games. VALORANT e seus assets são propriedade da Riot Games;
// uso aqui restrito a um protótipo de fã, sem fins comerciais.
// ---------------------------------------------------------------------------
import { COSMETICS } from "./cosmetics";
import type {
  StoreBalance,
  StoreCurrency,
  StoreOffer,
  StoreTab,
} from "./meta";

/** Saldos fictícios do jogador (apenas para a interface). */
export const STORE_BALANCES: StoreBalance[] = [
  { currency: "vp", amount: 5420 },
  { currency: "radianite", amount: 180 },
  { currency: "kingdom", amount: 12750 },
];

/** Riot ID fictício, associado às fixtures dev (não é uma conta real). */
export const STORE_RIOT_ID = { name: "PonkanDev", tag: "0001" };

export function balanceFor(currency: StoreCurrency): number {
  return STORE_BALANCES.find((b) => b.currency === currency)?.amount ?? 0;
}

function offer(id: string, currency: StoreCurrency, price: number, extra: Partial<StoreOffer> = {}): StoreOffer {
  const meta = COSMETICS[id];
  if (!meta) throw new Error(`Fixture de loja sem metadado: ${id}`);
  return { id, meta, currency, price, ...extra };
}

/** Quatro ofertas diárias (grade 2×2) — quantidade real da vitrine diária. */
export const DAILY_OFFERS: StoreOffer[] = [
  offer("prime-vandal", "vp", 1775),
  offer("spectrum-phantom", "vp", 2175),
  offer("glitchpop-operator", "vp", 2175),
  offer("singularity-sheriff", "vp", 875),
];

/**
 * Acessórios (compra com Kingdom Credits). Sem raridade: a fonte não classifica
 * acessórios em tiers. A grade se adapta à quantidade de itens.
 */
export const ACCESSORY_OFFERS: StoreOffer[] = [
  offer("buddy-rgx", "kingdom", 5200),
  offer("buddy-beckoner", "kingdom", 4200),
  offer("spray-hotseat", "kingdom", 2800),
  offer("card-dayglo", "kingdom", 4800),
  offer("card-dimensional", "kingdom", 5600),
  offer("title-dayone", "kingdom", 1500),
];

/**
 * Seis ofertas fictícias do Mercado Noturno (grade 3×2). Skins elegíveis: todas
 * têm raridade real Deluxe ou superior (skins Select não aparecem no Mercado
 * Noturno) e no máximo uma faca, como na regra oficial.
 */
export const NIGHT_MARKET_OFFERS: StoreOffer[] = [
  offer("elderflame-vandal", "vp", Math.round(2475 * (1 - 32 / 100)), { originalPrice: 2475, discount: 32 }),
  offer("magepunk-marshal", "vp", Math.round(1775 * (1 - 25 / 100)), { originalPrice: 1775, discount: 25 }),
  offer("rgx-phantom", "vp", Math.round(2175 * (1 - 40 / 100)), { originalPrice: 2175, discount: 40 }),
  offer("reaver-odin", "vp", Math.round(1775 * (1 - 30 / 100)), { originalPrice: 1775, discount: 30 }),
  offer("prime-karambit", "vp", Math.round(3550 * (1 - 20 / 100)), { originalPrice: 3550, discount: 20 }),
  offer("ion-vandal", "vp", Math.round(1775 * (1 - 35 / 100)), { originalPrice: 1775, discount: 35 }),
];

/** Fim sintético do Mercado Noturno (ancorado no carregamento; não é uma data real). */
const NIGHT_MARKET_END = Date.now() + 12 * 24 * 60 * 60 * 1000;

/**
 * Alvo da contagem regressiva por categoria. Diária e Acessórios usam ciclos
 * reais (meia-noite UTC / próxima segunda UTC); o Mercado Noturno usa um fim
 * sintético. Retorna null quando a categoria não tem renovação (ex.: Mercado
 * Noturno indisponível — não se inventa data de retorno).
 */
export function renewalTarget(tab: StoreTab, nightMarketAvailable: boolean): number | null {
  const now = new Date();
  if (tab === "daily") {
    const d = new Date(now);
    d.setUTCHours(24, 0, 0, 0);
    return d.getTime();
  }
  if (tab === "accessories") {
    const d = new Date(now);
    const add = ((8 - d.getUTCDay()) % 7) || 7;
    d.setUTCDate(d.getUTCDate() + add);
    d.setUTCHours(0, 0, 0, 0);
    return d.getTime();
  }
  return nightMarketAvailable ? NIGHT_MARKET_END : null;
}
