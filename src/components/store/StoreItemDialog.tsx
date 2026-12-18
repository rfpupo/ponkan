import { useEffect, useState } from "react";
import { Check, Image as ImageIcon, Link2, LoaderCircle, Play, X } from "lucide-react";
import { toast } from "sonner";
import { Button } from "../ui/button";
import { Dialog, DialogContent, DialogTitle } from "../ui/dialog";
import { writeClipboard } from "../../AppContextMenu";
import type { Language, Translate } from "../../i18n";
import type { CosmeticMeta, SkinMeta } from "../../store/cosmetics";
import type { StoreBalances } from "../../store/api";
import {
  CURRENCIES,
  pickText,
  RARITIES,
  type StoreOffer,
} from "../../store/meta";

/** Rótulo do aprimoramento real de cada nível (levelItem da fonte valorant-api.com). */
const LEVEL_ITEM_KEY: Record<string, string> = {
  base: "Base",
  vfx: "Efeitos visuais",
  animation: "Animação",
  finisher: "Finalizador",
  killcounter: "Contador de abates",
  soundeffects: "Efeitos sonoros",
};

const KIND_LABEL: Record<CosmeticMeta["kind"], string> = {
  skin: "Skin",
  buddy: "Chaveiro",
  spray: "Spray",
  card: "Card",
  title: "Título",
};

type CardView = "vertical" | "horizontal" | "avatar";

const CARD_VIEWS: { id: CardView; label: string }[] = [
  { id: "vertical", label: "Vertical" },
  { id: "horizontal", label: "Horizontal" },
  { id: "avatar", label: "Avatar" },
];

function cardArt(meta: Extract<CosmeticMeta, { kind: "card" }>, view: CardView): string | null {
  if (view === "horizontal") return meta.wideArt ?? null;
  if (view === "avatar") return meta.smallArt ?? null;
  return meta.largeArt ?? null;
}

/**
 * Detalhes de uma oferta fictícia com metadados reais do cosmético.
 * Skins: duas colunas equilibradas — à esquerda a prévia (imagem/vídeo),
 * variantes e ações de demonstração; à direita raridade, preço, saldos e
 * a lista de níveis/aprimoramentos. Cards de jogador têm controle segmentado
 * de formatos; sprays, chaveiros e títulos usam modais compactos.
 * A natureza fictícia dos dados é indicada uma única vez na Loja.
 */
export function StoreItemDialog({
  offer,
  t,
  language,
  onClose,
  balances,
  riotId,
}: {
  offer: StoreOffer | null;
  t: Translate;
  language: Language;
  onClose: () => void;
  /** Saldos reais (modo real); ausentes → fixtures fictícias. */
  balances?: StoreBalances;
  /** Riot ID real (name#tag); ausente → fixture fictícia. */
  riotId?: string;
}) {
  const [variantIdx, setVariantIdx] = useState(0);
  const [cardView, setCardView] = useState<CardView>("vertical");
  const [demoUrl, setDemoUrl] = useState<string | null>(null);
  const [demoLevel, setDemoLevel] = useState<number | null>(null);
  const [copying, setCopying] = useState(false);

  useEffect(() => {
    setVariantIdx(0);
    setCardView("vertical");
    setDemoUrl(null);
    setDemoLevel(null);
  }, [offer?.id]);

  if (!offer) {
    return (
      <Dialog open={false} onOpenChange={() => undefined}>
        <DialogContent aria-describedby={undefined}>
          <DialogTitle>{t("Detalhes do item")}</DialogTitle>
        </DialogContent>
      </Dialog>
    );
  }

  const { meta } = offer;
  const number = (value: number) => value.toLocaleString(language);
  const name = pickText(meta.name, language);
  const currency = CURRENCIES[offer.currency];
  const balance = balances?.[offer.currency] ?? 0;
  const enough = balance >= offer.price;
  const rarity = meta.kind === "skin" && meta.rarity ? RARITIES[meta.rarity] : null;
  const skin: SkinMeta | null = meta.kind === "skin" ? meta : null;
  const variant = skin?.variants[variantIdx] ?? null;
  const firstLevelVideo = skin?.levels.find((level) => level.videoUrl) ?? null;
  const videoUrl = variant?.videoUrl ?? firstLevelVideo?.videoUrl ?? null;
  // Nível destacado quando a demonstração em curso é a de um aprimoramento.
  const mainDemoLevel = variant?.videoUrl ? null : firstLevelVideo?.level ?? null;
  const origin = meta.kind === "card" || meta.kind === "title" || meta.kind === "spray" ? meta.origin ?? null : null;
  // Mesmo critério do card: desconto informado OU preço original maior.
  const discounted =
    offer.discount != null ||
    (offer.originalPrice != null && offer.originalPrice > offer.price);

  // Itens reais podem não ter arma/coleção classificadas: omite o que faltar.
  const subtitle = skin
    ? [
        skin.weapon ? pickText(skin.weapon, language) : null,
        skin.collection ? `${t("Coleção")} ${pickText(skin.collection, language)}` : null,
      ]
        .filter(Boolean)
        .join(" · ") || t(KIND_LABEL.skin)
    : t(KIND_LABEL[meta.kind]);
  const riotLabel = riotId ?? "";

  async function copyDemo() {
    if (!videoUrl || copying) return;
    setCopying(true);
    try {
      await writeClipboard(videoUrl);
      toast.success(t("Link da demonstração copiado"));
    } catch {
      toast.error(t("Não foi possível copiar o link"));
    } finally {
      setCopying(false);
    }
  }

  function playDemo(url: string, level: number | null) {
    setDemoUrl(url);
    setDemoLevel(level);
  }

  function stopDemo() {
    setDemoUrl(null);
    setDemoLevel(null);
  }

  function selectVariant(index: number) {
    setVariantIdx(index);
    // A demonstração acompanha a variante; sem vídeo próprio, volta à imagem.
    setDemoUrl((current) => (current ? skin?.variants[index]?.videoUrl ?? null : null));
    setDemoLevel(null);
  }

  function onDemoError() {
    toast.error(t("Não foi possível reproduzir a demonstração"));
    stopDemo();
  }

  const previewImage = skin ? variant?.image ?? skin.image
    : meta.kind === "card" ? cardArt(meta, cardView)
    : meta.kind === "spray" ? meta.transparentImage
    : meta.kind === "buddy" ? meta.image
    : null;

  const sizeClass = skin ? "ponkan-store-dialog-skin"
    : meta.kind === "card" ? "ponkan-store-dialog-card"
    : "ponkan-store-dialog-compact";

  const demoPlayer = demoUrl ? (
    <div className="ponkan-store-dialog-video">
      {/* Reprodução iniciada pelo usuário, na própria área de prévia. */}
      <video
        key={demoUrl}
        src={demoUrl}
        poster={previewImage ?? undefined}
        controls
        autoPlay
        playsInline
        onError={onDemoError}
      />
      <button type="button" className="ponkan-store-dialog-video-back" onClick={stopDemo}>
        <ImageIcon size={13} /> {t("Voltar à imagem")}
      </button>
    </div>
  ) : null;

  return (
    <Dialog open onOpenChange={(open) => { if (!open) onClose(); }}>
      <DialogContent
        className={`ponkan-store-dialog ${sizeClass}`}
        closeLabel={t("Fechar")}
        aria-describedby={undefined}
      >
        <DialogTitle className="ponkan-store-dialog-title">{name}</DialogTitle>
        <p className="ponkan-store-dialog-subtitle">{subtitle}</p>

        <div className="ponkan-store-dialog-body">
          {/* Coluna esquerda: apresentação visual, variantes e demonstração. */}
          <div className="ponkan-store-dialog-media">
            {skin ? (
              <div className="ponkan-store-dialog-frame">
                {demoPlayer ??
                  (previewImage ? (
                    <img
                      src={previewImage}
                      alt=""
                      className="ponkan-store-dialog-image"
                      onError={(e) => { e.currentTarget.style.display = "none"; }}
                    />
                  ) : null)}
              </div>
            ) : meta.kind === "title" ? (
              <div className="ponkan-store-title-card">
                {/* Prévia do título: Riot ID (real ou fictício) acima do texto. */}
                <span className="ponkan-store-title-riot">{riotLabel}</span>
                <span className="ponkan-store-title-text">{name}</span>
              </div>
            ) : previewImage ? (
              meta.kind === "card" ? (
                /* Área de altura fixa: alternar Vertical/Horizontal/Avatar não
                   redimensiona o modal; cada asset mantém sua proporção. */
                <div className="ponkan-store-dialog-card-frame">
                  <img
                    src={previewImage}
                    alt=""
                    className={`ponkan-store-dialog-image ponkan-store-dialog-image-${cardView}`}
                    onError={(e) => { e.currentTarget.style.display = "none"; }}
                  />
                </div>
              ) : (
                <img
                  src={previewImage}
                  alt=""
                  className={`ponkan-store-dialog-image ${meta.kind === "spray" || meta.kind === "buddy" ? "ponkan-store-dialog-image-transparent" : ""}`}
                  onError={(e) => { e.currentTarget.style.display = "none"; }}
                />
              )
            ) : null}

            {skin && skin.variants.length > 1 && (
              <section className="ponkan-store-dialog-section">
                <h3>{t("Variantes")}{variant ? ` — ${pickText(variant.name, language)}` : ""}</h3>
                <div className="ponkan-store-variants">
                  {skin.variants.map((entry, index) => (
                    <button
                      key={entry.id}
                      type="button"
                      className={`ponkan-store-variant ${index === variantIdx ? "active" : ""}`}
                      aria-pressed={index === variantIdx}
                      title={pickText(entry.name, language)}
                      onClick={() => selectVariant(index)}
                    >
                      {entry.swatch ? <img src={entry.swatch} alt="" /> : entry.image ? <img src={entry.image} alt="" /> : <span>{index + 1}</span>}
                    </button>
                  ))}
                </div>
              </section>
            )}

            {meta.kind === "card" && (
              <div className="ponkan-store-segmented" role="group" aria-label={t("Visualizações do card")}>
                {CARD_VIEWS.map((view) => (
                  <button
                    key={view.id}
                    type="button"
                    className={`ponkan-store-segment ${cardView === view.id ? "active" : ""}`}
                    aria-pressed={cardView === view.id}
                    onClick={() => setCardView(view.id)}
                  >
                    {t(view.label)}
                  </button>
                ))}
              </div>
            )}

            {videoUrl && (
              <div className="ponkan-store-dialog-actions">
                <Button onClick={() => playDemo(videoUrl, mainDemoLevel)}>
                  <Play size={14} /> {t("Ver demonstração")}
                </Button>
                <Button
                  variant="outline"
                  size="icon"
                  onClick={() => void copyDemo()}
                  disabled={copying}
                  title={t("Copia o link do vídeo oficial")}
                  aria-label={t("Copia o link do vídeo oficial")}
                >
                  {copying ? <LoaderCircle size={14} className="animate-spin" /> : <Link2 size={14} />}
                </Button>
              </div>
            )}
          </div>

          {/* Coluna direita: informações do item. */}
          <div className="ponkan-store-dialog-info">
            <div className="ponkan-store-dialog-meta">
              {rarity && (
                <span className="ponkan-store-chip" style={{ color: rarity.color }}>
                  <img src={rarity.icon} alt="" /> {t(rarity.nameKey)}
                </span>
              )}
              {origin && <span className="ponkan-store-chip muted">{t("Origem")}: {pickText(origin, language)}</span>}
            </div>

            <div className="ponkan-store-dialog-price">
              {discounted && offer.originalPrice != null && (
                <span className="ponkan-store-price-original">
                  <img src={currency.icon} alt="" /> {number(offer.originalPrice)}
                </span>
              )}
              <span className="ponkan-store-price-current">
                <img src={currency.icon} alt="" /> {number(offer.price)}
                <small>{currency.short}</small>
              </span>
              {offer.discount != null && offer.discount > 0 && (
                <span className="ponkan-store-discount">−{offer.discount}%</span>
              )}
            </div>
            {discounted && <p className="ponkan-store-dialog-promo">{t("Oferta do Mercado Noturno")}</p>}

            <div className={`ponkan-store-dialog-balance ${enough ? "" : "insufficient"}`}>
              <div className="ponkan-store-dialog-balance-row">
                <span className="ponkan-store-dialog-balance-label">{t("Saldo disponível")}</span>
                <span className="ponkan-store-dialog-balance-value">
                  {enough ? <Check size={14} /> : <X size={14} />}
                  <img src={currency.icon} alt="" /> {number(balance)} <small>{currency.short}</small>
                </span>
              </div>
              {enough ? (
                <div className="ponkan-store-dialog-balance-row">
                  <span
                    className="ponkan-store-dialog-balance-label ponkan-store-dialog-balance-estimate"
                    title={t("Estimativa hipotética — nenhuma compra é realizada")}
                  >
                    {t("Saldo após compra")}
                  </span>
                  <span className="ponkan-store-dialog-balance-value">
                    {number(balance - offer.price)} <small>{currency.short}</small>
                  </span>
                </div>
              ) : (
                <p className="ponkan-store-dialog-balance-note">{t("Saldo insuficiente")}</p>
              )}
            </div>

            {skin && skin.levels.length > 0 && (
              <section className="ponkan-store-dialog-section">
                <h3>{t("Níveis e aprimoramentos")}</h3>
                <ul className="ponkan-store-levels">
                  {skin.levels.map((level) => {
                    const active = demoUrl != null && demoLevel === level.level && demoUrl === level.videoUrl;
                    return (
                      <li key={level.level} className={active ? "active" : ""}>
                        <span className="ponkan-store-level-num">{String(level.level).padStart(2, "0")}</span>
                        <span className="ponkan-store-level-name">
                          {LEVEL_ITEM_KEY[level.item] ? t(LEVEL_ITEM_KEY[level.item]) : `${t("Nível")} ${level.level}`}
                        </span>
                        {level.videoUrl && (
                          <button
                            type="button"
                            className="ponkan-store-level-video"
                            aria-pressed={active}
                            onClick={() => playDemo(level.videoUrl as string, level.level)}
                            title={`${t("Ver demonstração")} — ${t("Nível")} ${level.level}`}
                          >
                            <Play size={12} />
                          </button>
                        )}
                      </li>
                    );
                  })}
                </ul>
              </section>
            )}
          </div>
        </div>
      </DialogContent>
    </Dialog>
  );
}
