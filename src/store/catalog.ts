// Resolução de metadados de cosméticos para o modo REAL da Loja.
// Itens fora da seleção local (COSMETICS) são resolvidos sob demanda na fonte
// comunitária valorant-api.com (1 requisição por item desconhecido), com cache
// em memória + localStorage. Artes/vídeos vêm das CDNs públicas já permitidas
// na CSP (media.valorant-api.com / valorant.dyn.riotcdn.net).
// Não inventa campos ausentes: raridade/coleção/arma/origem/swatch/vídeo ficam
// undefined/null e a interface omite o que não existir.
import {
  COSMETICS_BY_UUID,
  type CosmeticMeta,
  type CosmeticKind,
  type LocalizedText,
  type SkinVariant,
  type SkinLevel,
} from "./cosmetics";
import { TIER_BY_UUID, WEAPONS, THEMES, WEAPON_INDEX_BY_SKIN, LEVEL_TO_BASE } from "./catalog-index";

export type CatalogLang = "pt" | "en" | "es";

const API = "https://valorant-api.com/v1";
const ENDPOINT: Record<CosmeticKind, string> = {
  skin: "weapons/skins",
  buddy: "buddies",
  spray: "sprays",
  card: "playercards",
  title: "playertitles",
};
const API_LANG: Record<CatalogLang, string> = {
  pt: "pt-BR",
  en: "en-US",
  es: "es-ES",
};

// Cache de metadados públicos. A chave inclui o idioma; ao trocar o idioma a
// interface re-resolve (itens locais já têm pt/en/es; remotos são buscados no
// idioma ativo). Schema bumpado manualmente quando o catálogo é regenerado.
const SCHEMA = "ponkan.store.catalog.v1";
const memory = new Map<string, CosmeticMeta>();
const inflight = new Map<string, Promise<CosmeticMeta | null>>();
let lsCache: Record<string, CosmeticMeta> | null = null;

function loadLS(): Record<string, CosmeticMeta> {
  try {
    const raw = localStorage.getItem(SCHEMA);
    return raw ? (JSON.parse(raw) as Record<string, CosmeticMeta>) : {};
  } catch {
    return {};
  }
}
function persistLS(): void {
  try {
    localStorage.setItem(SCHEMA, JSON.stringify(lsCache ?? {}));
  } catch {
    /* quota/indisponível: cache em memória ainda funciona */
  }
}

const mono = (text: string): LocalizedText => ({ pt: text, en: text, es: text });
const str = (v: unknown): string | undefined =>
  typeof v === "string" && v.length > 0 ? v : undefined;

/** levelItem da fonte: null → "base"; "EEquippableSkinLevelItem::VFX" → "vfx". */
function levelItemToken(v: unknown): string {
  if (typeof v !== "string" || v.length === 0) return "base";
  const suffix = v.includes("::") ? v.split("::").pop() ?? v : v;
  return suffix.toLowerCase();
}

/** Metadado local instantâneo (seleção fictícia original), se o UUID existir. */
export function localCosmetic(uuid: string): CosmeticMeta | undefined {
  return COSMETICS_BY_UUID[uuid];
}

/**
 * Metadado mínimo para item real não resolvível (fonte fora do ar/UUID desconhecido).
 * Não inventa nome real: recebe o rótulo neutro da interface. A Loja continua
 * exibindo as demais ofertas válidas.
 */
export function fallbackMeta(
  uuid: string,
  kind: CosmeticKind,
  label: LocalizedText,
): CosmeticMeta {
  switch (kind) {
    case "skin":
      return { kind: "skin", uuid, name: label, variants: [], levels: [] };
    case "spray":
      return { kind: "spray", uuid, name: label, animationUrl: null, origin: null };
    case "card":
      return { kind: "card", uuid, name: label };
    case "title":
      return { kind: "title", uuid, name: label };
    default:
      return { kind: "buddy", uuid, name: label };
  }
}

/**
 * Resolve o metadado de um item real. Retorna null se a fonte não responder ou
 * o item não existir — a Loja exibe um fallback sem derrubar as demais ofertas.
 */
export async function resolveCosmetic(
  uuid: string,
  kind: CosmeticKind,
  lang: CatalogLang,
): Promise<CosmeticMeta | null> {
  // Ofertas referenciam UUIDs de nível (skin/buddy/spray); traduz para o UUID base.
  // Cards/titles já usam o UUID base (ausentes do mapa → identidade).
  const id = LEVEL_TO_BASE[uuid] ?? uuid;
  const local = COSMETICS_BY_UUID[id];
  if (local) return local;
  const key = `${id}_${lang}`;
  const cached = memory.get(key);
  if (cached) return cached;
  if (!lsCache) lsCache = loadLS();
  const fromLS = lsCache[key];
  if (fromLS) {
    memory.set(key, fromLS);
    return fromLS;
  }
  const pending = inflight.get(key);
  if (pending) return pending;
  const promise = fetchAndNormalize(id, kind, lang)
    .then((meta) => {
      if (meta) {
        memory.set(key, meta);
        lsCache![key] = meta;
        persistLS();
      }
      inflight.delete(key);
      return meta;
    })
    .catch(() => {
      inflight.delete(key);
      return null;
    });
  inflight.set(key, promise);
  return promise;
}

async function fetchAndNormalize(
  uuid: string,
  kind: CosmeticKind,
  lang: CatalogLang,
): Promise<CosmeticMeta | null> {
  const res = await fetch(
    `${API}/${ENDPOINT[kind]}/${uuid}?language=${API_LANG[lang]}`,
    { headers: { Accept: "application/json" } },
  );
  if (!res.ok) return null;
  const json = (await res.json()) as { data?: Record<string, unknown> };
  const d = json.data;
  if (!d) return null;
  const name = mono(str(d.displayName) ?? "");
  const icon = str(d.displayIcon);

  if (kind === "skin") {
    const wi = WEAPON_INDEX_BY_SKIN[uuid];
    const weapon = wi != null ? WEAPONS[wi] : undefined;
    const chromas = Array.isArray(d.chromas) ? d.chromas : [];
    const levelsRaw = Array.isArray(d.levels) ? d.levels : [];
    const variants: SkinVariant[] = chromas.map((c) => {
      const o = c as Record<string, unknown>;
      return {
        id: str(o.uuid) ?? uuid,
        name: mono(str(o.displayName) ?? ""),
        image: str(o.fullRender) ?? str(o.displayIcon),
        swatch: str(o.swatch) ?? null,
        videoUrl: str(o.streamedVideo) ?? null,
      };
    });
    const levels: SkinLevel[] = levelsRaw.map((l, i) => {
      const o = l as Record<string, unknown>;
      return {
        level: i + 1,
        item: levelItemToken(o.levelItem),
        videoUrl: str(o.streamedVideo) ?? null,
      };
    });
    return {
      kind: "skin",
      uuid,
      name,
      weapon: weapon?.name,
      collection: THEMES[str(d.themeUuid) ?? ""],
      rarity: TIER_BY_UUID[str(d.contentTierUuid) ?? ""],
      melee: weapon?.melee,
      image: icon ?? str(d.fullRender),
      variants,
      levels,
    };
  }
  if (kind === "buddy") {
    return { kind: "buddy", uuid, name, image: icon };
  }
  if (kind === "spray") {
    return {
      kind: "spray",
      uuid,
      name,
      image: icon,
      transparentImage: str(d.fullTransparentIcon) ?? icon,
      animationUrl: str(d.animationGif) ?? null,
      origin: null,
    };
  }
  if (kind === "card") {
    return {
      kind: "card",
      uuid,
      name,
      largeArt: str(d.largeArt),
      wideArt: str(d.wideArt),
      smallArt: str(d.smallArt),
    };
  }
  return {
    kind: "title",
    uuid,
    name: mono(str(d.titleText) ?? str(d.displayName) ?? ""),
  };
}

/** Limpa o cache em memória (metadados públicos não dependem da conta). */
export function clearCatalogMemory(): void {
  memory.clear();
  inflight.clear();
}
