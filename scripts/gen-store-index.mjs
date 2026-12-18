// Gera src/store/catalog-index.ts (índice compacto UUID→classificação) a partir do
// cache local da valorant-api.com. NÃO bundleia o catálogo completo nem imagens.
// Uso: node scripts/gen-store-index.mjs <cacheDir>
// Sem argumento, usa %LOCALAPPDATA%\store-api (cache local, não versionado).
import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const defaultCache = join(process.env.LOCALAPPDATA ?? process.env.HOME ?? ".", "store-api");
const cacheDir = process.argv[2] || defaultCache;
const langs = { pt: "pt-BR", en: "en-US", es: "es-ES" };
const read = (base, lang) =>
  JSON.parse(readFileSync(join(cacheDir, `${base}.${lang}.json`), "utf8")).data;

const loc = (objs) => ({
  pt: objs.pt.displayName ?? "",
  en: objs.en.displayName ?? "",
  es: objs.es.displayName ?? "",
});

// Armas (21) com a lista de skins pertencentes; melee pela categoria oficial.
const weaponsByLang = Object.fromEntries(
  Object.entries(langs).map(([k, l]) => [k, read("weapons", l)]),
);
const weapons = weaponsByLang.en.map((w, i) => ({
  name: loc({ pt: weaponsByLang.pt[i], en: w, es: weaponsByLang.es[i] }),
  melee: w.category === "EEquippableCategory::Melee",
  skins: w.skins.map((s) => s.uuid),
}));

// Coleções (themes) e raridades (contenttiers).
const themesByLang = Object.fromEntries(
  Object.entries(langs).map(([k, l]) => [k, read("themes", l)]),
);
const themes = {};
themesByLang.en.forEach((t, i) => {
  themes[t.uuid] = loc({ pt: themesByLang.pt[i], en: t, es: themesByLang.es[i] });
});
const tierDevToRarity = {
  Select: "select",
  Deluxe: "deluxe",
  Premium: "premium",
  Exclusive: "exclusive",
  Ultra: "ultra",
};
const tiers = {};
for (const t of read("contenttiers", "en-US")) {
  const r = tierDevToRarity[t.devName];
  if (r) tiers[t.uuid] = r;
}

// Ofertas diárias/NM/acessórios referenciam UUIDs de NÍVEL (skins/buddies/sprays),
// não o UUID base. Mapa nível→base para resolver os metadados corretamente.
// UUIDs são independentes de idioma; usa en-US como fonte estrutural.
const levelToBase = {};
for (const base of ["weapons_skins", "buddies", "sprays"]) {
  for (const item of read(base, "en-US")) {
    for (const l of item.levels ?? []) {
      if (l.uuid) levelToBase[l.uuid] = item.uuid;
    }
  }
}

const j = (v) => JSON.stringify(v);
const out = `// Gerado por scripts/gen-store-index.mjs a partir do cache valorant-api.com.
// Não editar à mão. Índice compacto de classificação (armas/coleções/raridades);
// artes, variantes e níveis são resolvidos sob demanda em catalog.ts.
import type { LocalizedText } from "./cosmetics";
import type { StoreRarity } from "./fixtures";

export const TIER_BY_UUID: Record<string, StoreRarity> = ${j(tiers)};

export const WEAPONS: { name: LocalizedText; melee: boolean; skins: string[] }[] = ${j(weapons)};

export const THEMES: Record<string, LocalizedText> = ${j(themes)};

/** UUID de nível (skin/buddy/spray) → UUID base do cosmético. */
export const LEVEL_TO_BASE: Record<string, string> = ${j(levelToBase)};

/** UUID da skin → índice em WEAPONS (construído uma vez em runtime). */
export const WEAPON_INDEX_BY_SKIN: Record<string, number> = (() => {
  const map: Record<string, number> = {};
  WEAPONS.forEach((w, i) => w.skins.forEach((uuid) => (map[uuid] = i)));
  return map;
})();
`;
const dest = join(process.cwd(), "src", "store", "catalog-index.ts");
writeFileSync(dest, out, "utf8");
const skinCount = weapons.reduce((n, w) => n + w.skins.length, 0);
console.log(
  `catalog-index.ts: ${weapons.length} armas, ${Object.keys(themes).length} coleções, ${Object.keys(tiers).length} raridades, ${skinCount} skins, ${Object.keys(levelToBase).length} níveis→base`,
);
