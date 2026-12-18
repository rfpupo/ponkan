// Metadados compartilhados da Loja (usados tanto pela conta real quanto pelo
// modo sintético de desenvolvimento). Nenhum dado fictício vive aqui: apenas
// tipos, ícones/nomes de moeda e raridade e textos localizados.
import kingdomIcon from "../assets/store/kingdom.png";
import radianiteIcon from "../assets/store/radianite.png";
import rarityDeluxe from "../assets/store/rarity-deluxe.png";
import rarityExclusive from "../assets/store/rarity-exclusive.png";
import rarityPremium from "../assets/store/rarity-premium.png";
import raritySelect from "../assets/store/rarity-select.png";
import rarityUltra from "../assets/store/rarity-ultra.png";
import vpIcon from "../assets/store/vp.png";
import type { CosmeticMeta } from "./cosmetics";

export type { StoreRarity } from "./cosmetics";
import type { StoreRarity } from "./cosmetics";

export type StoreCurrency = "vp" | "radianite" | "kingdom";
export type StoreTab = "daily" | "accessories" | "nightmarket";

export interface StoreOffer {
  id: string;
  /** Metadado público real do cosmético (fonte: valorant-api.com). */
  meta: CosmeticMeta;
  currency: StoreCurrency;
  /** Preço (real na conta conectada; fictício apenas no modo sintético dev). */
  price: number;
  /** Apenas para ofertas promocionais (Mercado Noturno). */
  originalPrice?: number;
  discount?: number;
}

export interface StoreBalance {
  currency: StoreCurrency;
  amount: number;
}

export type StoreLanguage = "pt-BR" | "en-US" | "es-ES";

export const CURRENCIES: Record<
  StoreCurrency,
  { icon: string; short: string; nameKey: string }
> = {
  vp: { icon: vpIcon, short: "VP", nameKey: "VALORANT Points" },
  radianite: { icon: radianiteIcon, short: "RP", nameKey: "Radianite Points" },
  kingdom: { icon: kingdomIcon, short: "KC", nameKey: "Kingdom Credits" },
};

export const RARITIES: Record<
  StoreRarity,
  { icon: string; nameKey: string; color: string }
> = {
  select: { icon: raritySelect, nameKey: "Edição Select", color: "#5a9fe2" },
  deluxe: { icon: rarityDeluxe, nameKey: "Edição Deluxe", color: "#009587" },
  premium: { icon: rarityPremium, nameKey: "Edição Premium", color: "#d1548d" },
  exclusive: { icon: rarityExclusive, nameKey: "Edição Exclusive", color: "#f5955b" },
  ultra: { icon: rarityUltra, nameKey: "Edição Ultra", color: "#fad663" },
};

export const STORE_TABS: { id: StoreTab; labelKey: string }[] = [
  { id: "daily", labelKey: "Diária" },
  { id: "accessories", labelKey: "Acessórios" },
  { id: "nightmarket", labelKey: "Mercado Noturno" },
];

/** Texto localizado no idioma da interface (chaves pt/en/es da fonte). */
export function pickText(
  text: { pt: string; en: string; es: string },
  language: StoreLanguage,
): string {
  return language === "en-US" ? text.en : language === "es-ES" ? text.es : text.pt;
}

export function formatRemaining(ms: number): string {
  const total = Math.max(0, Math.floor(ms / 1000));
  const days = Math.floor(total / 86400);
  const hours = Math.floor((total % 86400) / 3600);
  const minutes = Math.floor((total % 3600) / 60);
  const seconds = total % 60;
  const pad = (n: number) => String(n).padStart(2, "0");
  if (days > 0) return `${days}d ${pad(hours)}h ${pad(minutes)}m`;
  return `${pad(hours)}:${pad(minutes)}:${pad(seconds)}`;
}
