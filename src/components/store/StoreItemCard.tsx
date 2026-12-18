import { useState } from "react";
import type { Translate } from "../../i18n";
import type { CosmeticMeta } from "../../store/cosmetics";
import {
  CURRENCIES,
  pickText,
  RARITIES,
  type StoreLanguage,
  type StoreOffer,
} from "../../store/meta";

type Props = {
  offer: StoreOffer;
  language: StoreLanguage;
  t: Translate;
  onOpen: (offer: StoreOffer) => void;
  /** Riot ID real (name#tag) no modo real; ausente → fixture fictícia. */
  riotId?: string;
};

/** Chave de tradução do tipo do cosmético (sem raridade para acessórios). */
export function storeKindKey(kind: CosmeticMeta["kind"]): string {
  switch (kind) {
    case "skin":
      return "Skin";
    case "buddy":
      return "Chaveiro";
    case "spray":
      return "Spray";
    case "card":
      return "Card";
    default:
      return "Título";
  }
}

/** Imagem de vitrine: cards usam a arte horizontal (legível em altura baixa). */
export function storeCardImage(meta: CosmeticMeta): string | null {
  switch (meta.kind) {
    case "card":
      return meta.wideArt ?? null;
    case "title":
      return null;
    case "spray":
      // Versão completa e transparente (a miniatura oficial vem cortada).
      return meta.transparentImage ?? meta.image ?? null;
    default:
      return meta.image ?? null;
  }
}

/** Card de oferta da Loja; referência visual: cards de perfil (ProfileRow). */
export function StoreItemCard({ offer, language, t, onOpen, riotId }: Props) {
  const { meta } = offer;
  const currency = CURRENCIES[offer.currency];
  const name = pickText(meta.name, language);
  // Arte ausente ou quebrada → placeholder neutro (nunca img src vazio).
  const [broken, setBroken] = useState(false);
  const image = broken ? null : storeCardImage(meta);
  const rarity = meta.kind === "skin" && meta.rarity ? RARITIES[meta.rarity] : null;
  const discounted =
    offer.discount != null ||
    (offer.originalPrice != null && offer.originalPrice > offer.price);
  // A categoria secundária só aparece quando acrescenta informação útil:
  // se o nome do item já a contém de forma inequívoca, não repetimos.
  // Itens reais podem não ter arma classificada → usa o rótulo do tipo.
  const secondary =
    meta.kind === "skin"
      ? meta.weapon
        ? pickText(meta.weapon, language)
        : t(storeKindKey(meta.kind))
      : t(storeKindKey(meta.kind));
  const subtitle = name.toLowerCase().includes(secondary.toLowerCase()) ? null : secondary;
  const riotLabel = riotId ?? "";

  return (
    <button
      type="button"
      className="ponkan-store-card"
      onClick={() => onOpen(offer)}
      aria-label={`${name}${subtitle ? ` — ${subtitle}` : ""}`}
    >
      <div className="ponkan-store-card-media">
        {image ? (
          <img src={image} alt="" draggable={false} onError={() => setBroken(true)} />
        ) : meta.kind === "title" ? (
          <span className="ponkan-store-title-preview" aria-hidden="true">
            {/* Mesma prévia personalizada do modal: Riot ID + título. */}
            <span className="ponkan-store-title-preview-riot">{riotLabel}</span>
            <span className="ponkan-store-title-preview-name">{name}</span>
          </span>
        ) : (
          <span className="ponkan-store-card-missing">{t("Cosmético indisponível")}</span>
        )}
        {rarity && (
          <img
            className="ponkan-store-rarity"
            src={rarity.icon}
            alt={t(rarity.nameKey)}
            title={t(rarity.nameKey)}
            draggable={false}
          />
        )}
      </div>
      <div className="ponkan-store-card-body">
        <div className="ponkan-store-card-name">
          <span className="ponkan-store-card-title">{name}</span>
          {subtitle && <span className="ponkan-store-card-subtitle">{subtitle}</span>}
        </div>
        <div className="ponkan-store-card-price">
          {discounted && offer.originalPrice != null && (
            <span className="ponkan-store-price-original">
              <img src={currency.icon} alt="" draggable={false} />
              {offer.originalPrice.toLocaleString(language)}
            </span>
          )}
          <span className="ponkan-store-price-current">
            <img src={currency.icon} alt="" draggable={false} />
            {offer.price.toLocaleString(language)}
            <small>{currency.short}</small>
          </span>
          {offer.discount != null && (
            <span className="ponkan-store-discount">-{offer.discount}%</span>
          )}
        </div>
      </div>
    </button>
  );
}
