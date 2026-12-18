//! Loja REAL do VALORANT — visualizador local, somente leitura, sob demanda.
//!
//! Reaproveita a sessão do Riot Client (riot.rs): lockfile → entitlements →
//! aliases/region locais → storefront/wallet remotos (pd.{shard}.a.pvp.net).
//! Nenhuma compra/escrita; nenhum polling. O frontend resolve os metadados
//! públicos (catalog.ts); aqui normalizamos identificadores, preços e prazos.
//!
//! Interfaces NÃO oficiais (comunidade), sujeitas a mudança por patch. Fatos
//! confirmados por documentação/código público (valapidocs.techchrism.me,
//! HeyM1ke/ValorantClientAPI, exoflex6/Storefront, RiisDev/RadiantConnect) e
//! metadados públicos valorant-api.com. Ver docs/API-DATA-MAP.md.
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::async_runtime::Mutex as AsyncMutex;

use crate::riot;

// ── Constantes verificadas (valorant-api.com/v1/currencies, 2026-12-18) ──
const CURRENCY_VP: &str = "85ad13f7-3d1b-5128-9eb2-7cd8ee0b5741";
const CURRENCY_KC: &str = "85ca954a-41f2-ce94-9b45-8ca3dd39a00d";
const CURRENCY_RP: &str = "e59aa87c-4cbf-517a-5983-6e81511be9b7";

// ItemTypeID → tipo de cosmético (HeyM1ke/ValorantClientAPI PlayerStore.md).
const ITEM_SKIN_LEVEL: &str = "e7c63390-eda7-46e0-bb7a-a6abdacd2433";
const ITEM_SKIN_CHROMA: &str = "3ad1b2b2-acdb-4524-852f-954a76ddae0a";
const ITEM_BUDDY: &str = "dd3bf334-87f3-40bd-b043-682a57a8dc3a";
const ITEM_SPRAY: &str = "d5f120f8-ff8c-4aac-92ea-f2b5acbe9475";
const ITEM_CARD: &str = "3f296c07-64c3-494c-923b-fe692a4fa1bd";
const ITEM_TITLE: &str = "de7caa6b-adf7-4588-bbd1-143831e786c6";

// X-Riot-ClientPlatform: base64 de JSON Windows constante aceito pelos serviços
// pd (techchrism + exoflex6 + RadiantConnect). Não é segredo.
const CLIENT_PLATFORM: &str = "ew0KCSJwbGF0Zm9ybVR5cGUiOiAiUEMiLA0KCSJwbGF0Zm9ybU9TIjogIldpbmRvd3MiLA0KCSJwbGF0Zm9ybU9TVmVyc2lvbiI6ICIxMC4wLjE5MDQyLjEuMjU2LjY0Yml0IiwNCgkicGxhdGZvcm1DaGlwc2V0IjogIlVua25vd24iDQp9";

const VERSION_TTL: Duration = Duration::from_secs(3600);
/// Snapshot em memória: reutilizado por no máximo 60 s (abas/ofertas), nunca
/// até a rotação das ofertas — saldos precisam refletir compras recentes.
const CACHE_TTL: Duration = Duration::from_secs(60);
const MAX_RESPONSE: usize = 8 * 1024 * 1024;

// ── Modelos internos (camelCase → contrato src/store/api.ts) ──
#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct StoreSnapshot {
    account: StoreAccount,
    balances: StoreBalances,
    daily: StorePanel,
    accessories: StorePanel,
    night_market: NightMarketPanel,
    fetched_at: u64,
}
#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct StoreAccount {
    riot_id: RiotId,
    region: String,
    shard: String,
}
#[derive(Serialize, Clone)]
struct RiotId {
    name: String,
    tag: String,
}
#[derive(Serialize, Clone)]
struct StoreBalances {
    vp: u64,
    radianite: u64,
    kingdom: u64,
}
#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct StorePanel {
    offers: Vec<RawOffer>,
    remaining_seconds: u64,
}
#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct NightMarketPanel {
    available: bool,
    offers: Vec<RawOffer>,
    remaining_seconds: Option<u64>,
}
#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct RawOffer {
    offer_id: String,
    item_uuid: String,
    kind: String,
    currency: String,
    price: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    original_price: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    discount: Option<u64>,
}

// ── Respostas externas (PascalCase da Riot; snake_case nos endpoints locais) ──
#[derive(Deserialize)]
struct AliasesResponse {
    game_name: String,
    tag_line: String,
}
#[derive(Deserialize)]
struct RegionLocale {
    region: String,
}
#[derive(Deserialize)]
struct VersionResponse {
    data: VersionData,
}
#[derive(Deserialize)]
struct VersionData {
    #[serde(rename = "riotClientVersion")]
    riot_client_version: String,
}
#[derive(Deserialize)]
struct StorefrontResponse {
    #[serde(rename = "SkinsPanelLayout")]
    skins: Option<SkinsPanel>,
    #[serde(rename = "AccessoryStore")]
    accessory: Option<AccessoryStore>,
    #[serde(rename = "BonusStore")]
    bonus: Option<BonusStore>,
}
#[derive(Deserialize)]
struct SkinsPanel {
    #[serde(rename = "SingleItemStoreOffers", default)]
    offers: Vec<OfferRaw>,
    #[serde(rename = "SingleItemOffersRemainingDurationInSeconds", default)]
    remaining: u64,
}
#[derive(Deserialize)]
struct OfferRaw {
    #[serde(rename = "OfferID")]
    offer_id: String,
    #[serde(rename = "Cost", default)]
    cost: HashMap<String, u64>,
    #[serde(rename = "Rewards", default)]
    rewards: Vec<Reward>,
}
#[derive(Deserialize)]
struct Reward {
    #[serde(rename = "ItemTypeID")]
    item_type: String,
    #[serde(rename = "ItemID")]
    item_id: String,
}
#[derive(Deserialize)]
struct AccessoryStore {
    #[serde(rename = "AccessoryStoreOffers", default)]
    offers: Vec<AccessoryOfferRaw>,
    #[serde(rename = "AccessoryStoreRemainingDurationInSeconds", default)]
    remaining: u64,
}
#[derive(Deserialize)]
struct AccessoryOfferRaw {
    #[serde(rename = "Offer")]
    offer: OfferRaw,
}
#[derive(Deserialize)]
struct BonusStore {
    #[serde(rename = "BonusStoreOffers", default)]
    offers: Vec<BonusOfferRaw>,
    #[serde(rename = "BonusStoreRemainingDurationInSeconds", default)]
    remaining: u64,
}
#[derive(Deserialize)]
struct BonusOfferRaw {
    #[serde(rename = "Offer")]
    offer: OfferRaw,
    #[serde(rename = "DiscountPercent", default)]
    discount_percent: u64,
    #[serde(rename = "DiscountCosts", default)]
    discount_costs: HashMap<String, u64>,
}
#[derive(Deserialize)]
struct WalletResponse {
    #[serde(rename = "Balances", default)]
    balances: HashMap<String, u64>,
}

// ── Normalização pura (testável sem rede) ──

/// ItemTypeID → CosmeticKind suportado. Tipos desconhecidos (ex.: flex) caem em
/// "buddy" apenas como veículo visual; o UUID não resolve e a interface mostra
/// "Item desconhecido" com o preço real (não inventa nome/categoria reais).
fn map_kind(item_type: &str) -> &'static str {
    match item_type {
        ITEM_SKIN_LEVEL | ITEM_SKIN_CHROMA => "skin",
        ITEM_SPRAY => "spray",
        ITEM_CARD => "card",
        ITEM_TITLE => "title",
        ITEM_BUDDY => "buddy",
        _ => "buddy",
    }
}

/// Primeira moeda conhecida presente no mapa de custo → (currency, valor).
fn cost_currency(cost: &HashMap<String, u64>) -> Option<(&'static str, u64)> {
    for (uuid, currency) in [
        (CURRENCY_VP, "vp"),
        (CURRENCY_KC, "kingdom"),
        (CURRENCY_RP, "radianite"),
    ] {
        if let Some(amount) = cost.get(uuid) {
            return Some((currency, *amount));
        }
    }
    None
}

fn first_reward(offer: &OfferRaw) -> Option<&Reward> {
    offer.rewards.first()
}

fn normalize_daily(panel: &SkinsPanel) -> StorePanel {
    let offers = panel
        .offers
        .iter()
        .filter_map(|o| {
            let reward = first_reward(o)?;
            let (currency, price) = cost_currency(&o.cost)?;
            Some(RawOffer {
                offer_id: o.offer_id.clone(),
                item_uuid: reward.item_id.clone(),
                kind: map_kind(&reward.item_type).to_string(),
                currency: currency.to_string(),
                price,
                original_price: None,
                discount: None,
            })
        })
        .collect();
    StorePanel { offers, remaining_seconds: panel.remaining }
}

fn normalize_accessories(store: &AccessoryStore) -> StorePanel {
    let offers = store
        .offers
        .iter()
        .filter_map(|a| {
            let o = &a.offer;
            let reward = first_reward(o)?;
            let (currency, price) = cost_currency(&o.cost)?;
            Some(RawOffer {
                offer_id: o.offer_id.clone(),
                item_uuid: reward.item_id.clone(),
                kind: map_kind(&reward.item_type).to_string(),
                currency: currency.to_string(),
                price,
                original_price: None,
                discount: None,
            })
        })
        .collect();
    StorePanel { offers, remaining_seconds: store.remaining }
}

fn normalize_night(bonus: Option<&BonusStore>) -> NightMarketPanel {
    let Some(store) = bonus else {
        // BonusStore ausente = evento inativo (indisponível ≠ falha).
        return NightMarketPanel { available: false, offers: vec![], remaining_seconds: None };
    };
    let offers = store
        .offers
        .iter()
        .filter_map(|b| {
            let o = &b.offer;
            let reward = first_reward(o)?;
            let (currency, original) = cost_currency(&o.cost)?;
            // Preço promocional real (DiscountCosts); fallback para o custo cheio.
            let price = b.discount_costs.get(CURRENCY_VP).copied().unwrap_or(original);
            Some(RawOffer {
                offer_id: o.offer_id.clone(),
                item_uuid: reward.item_id.clone(),
                kind: map_kind(&reward.item_type).to_string(),
                currency: currency.to_string(),
                price,
                original_price: Some(original),
                discount: Some(b.discount_percent),
            })
        })
        .collect();
    NightMarketPanel {
        available: true,
        offers,
        remaining_seconds: Some(store.remaining),
    }
}

fn balances_from(wallet: &WalletResponse) -> StoreBalances {
    StoreBalances {
        vp: wallet.balances.get(CURRENCY_VP).copied().unwrap_or(0),
        radianite: wallet.balances.get(CURRENCY_RP).copied().unwrap_or(0),
        kingdom: wallet.balances.get(CURRENCY_KC).copied().unwrap_or(0),
    }
}

/// br/latam/na → shard "na"; eu/ap/kr mantêm o próprio shard.
fn shard_for(region: &str) -> &'static str {
    match region {
        "eu" => "eu",
        "ap" => "ap",
        "kr" => "kr",
        _ => "na",
    }
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

// ── Cache em memória (por conta/sessão) + porta de concorrência ──
struct Cached {
    subject: String,
    shard: String,
    snapshot: StoreSnapshot,
    expires_at: u64,
}
static CACHE: Mutex<Option<Cached>> = Mutex::new(None);
static FETCH_GATE: AsyncMutex<()> = AsyncMutex::const_new(());
static VERSION: AsyncMutex<Option<(String, Instant)>> = AsyncMutex::const_new(None);

fn cache_get(subject: &str, shard: &str) -> Option<StoreSnapshot> {
    let guard = CACHE.lock().ok()?;
    let cached = guard.as_ref()?;
    if cached.subject == subject && cached.shard == shard && now_ms() < cached.expires_at {
        Some(cached.snapshot.clone())
    } else {
        None
    }
}
fn cache_put(subject: String, shard: String, snapshot: StoreSnapshot, expires_at: u64) {
    if let Ok(mut guard) = CACHE.lock() {
        *guard = Some(Cached { subject, shard, snapshot, expires_at });
    }
}

// ── Comunicação externa ──

fn remote_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .https_only(true)
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|_| "network: não foi possível iniciar a comunicação com a Loja.".to_string())
}

/// Lê o corpo JSON com teto de tamanho (mesmo padrão de riot.rs).
async fn json_limited<T: serde::de::DeserializeOwned>(
    mut response: reqwest::Response,
    message: &str,
) -> Result<T, String> {
    let mut body: Vec<u8> = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| message.to_string())? {
        if body.len() + chunk.len() > MAX_RESPONSE {
            return Err(message.to_string());
        }
        body.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&body).map_err(|_| message.to_string())
}

/// Versão do cliente aceita pelo header X-Riot-ClientVersion.
fn valid_version(version: &str) -> bool {
    !version.is_empty()
        && version.len() <= 64
        && version
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

/// Versão do cliente via metadado público (cache 1h; stale em falha de rede).
async fn client_version(client: &reqwest::Client) -> Result<String, String> {
    {
        let guard = VERSION.lock().await;
        if let Some((version, at)) = guard.as_ref() {
            if at.elapsed() < VERSION_TTL {
                return Ok(version.clone());
            }
        }
    }
    let fetched: Result<String, String> = async {
        let resp = client
            .get("https://valorant-api.com/v1/version")
            .send()
            .await
            .map_err(|_| "network".to_string())?;
        if !resp.status().is_success() {
            return Err("network".to_string());
        }
        let v: VersionResponse = json_limited(resp, "network").await?;
        if !valid_version(&v.data.riot_client_version) {
            return Err("network".to_string());
        }
        Ok(v.data.riot_client_version)
    }
    .await;
    if let Ok(version) = fetched {
        let mut guard = VERSION.lock().await;
        *guard = Some((version.clone(), Instant::now()));
        return Ok(version);
    }
    // Falha de rede: usa cache stale se existir.
    let guard = VERSION.lock().await;
    if let Some((version, _)) = guard.as_ref() {
        return Ok(version.clone());
    }
    Err("network: não foi possível obter a versão do cliente.".to_string())
}

fn pd_headers(
    builder: reqwest::RequestBuilder,
    session: &riot::Session,
    version: &str,
) -> reqwest::RequestBuilder {
    builder
        .bearer_auth(&session.access)
        .header("X-Riot-Entitlements-JWT", &session.entitlement)
        .header("X-Riot-ClientPlatform", CLIENT_PLATFORM)
        .header("X-Riot-ClientVersion", version)
}

/// Mapeia falhas de transporte/HTTP para códigos estáveis do frontend.
fn http_error(status: reqwest::StatusCode) -> String {
    let code = status.as_u16();
    if code == 401 || code == 403 {
        format!("auth_failed: a Loja recusou a sessão (HTTP {code}).")
    } else if code == 429 {
        "network: limite de requisições atingido; tente novamente em instantes.".to_string()
    } else {
        format!("unexpected: a Loja respondeu HTTP {code}.")
    }
}

async fn local_json<T: serde::de::DeserializeOwned>(
    client: &reqwest::Client,
    creds: &riot::ClientCredentials,
    path: &str,
) -> Result<T, String> {
    let response = client
        .get(format!("{}://127.0.0.1:{}{}", creds.protocol, creds.port, path))
        .basic_auth("riot", Some(&creds.password))
        .send()
        .await
        .map_err(|_| "no_session: falha ao consultar o Riot Client local.".to_string())?;
    if !response.status().is_success() {
        return Err(format!("no_session: Riot Client local HTTP {}.", response.status().as_u16()));
    }
    response
        .json::<T>()
        .await
        .map_err(|_| "no_session: resposta local inesperada do Riot Client.".to_string())
}

/// Consulta o storefront v3 (POST body {}). Reautentica 1x em 400/401/403.
async fn fetch_storefront(
    client: &reqwest::Client,
    shard: &str,
    subject: &str,
    session: &riot::Session,
    version: &str,
) -> Result<StorefrontResponse, String> {
    let url = format!("https://pd.{shard}.a.pvp.net/store/v3/storefront/{subject}");
    let mut current = session.clone();
    for attempt in 0..2 {
        let response = pd_headers(client.post(&url).json(&serde_json::json!({})), &current, version)
            .send()
            .await
            .map_err(|_| "network: falha de conexão com a Loja.".to_string())?;
        let status = response.status();
        if status.is_success() {
            return json_limited::<StorefrontResponse>(
                response,
                "unexpected: resposta da Loja em formato inesperado.",
            )
            .await;
        }
        // Sessão expirada/claims inválidos: reobtém tokens locais e tenta 1x.
        if attempt == 0 && matches!(status.as_u16(), 400 | 401 | 403) {
            if let Ok(fresh) = riot::fetch_session().await {
                current = fresh;
                continue;
            }
        }
        return Err(http_error(status));
    }
    Err("auth_failed: não foi possível autenticar na Loja.".to_string())
}

async fn fetch_wallet(
    client: &reqwest::Client,
    shard: &str,
    subject: &str,
    session: &riot::Session,
    version: &str,
) -> Result<WalletResponse, String> {
    let url = format!("https://pd.{shard}.a.pvp.net/store/v1/wallet/{subject}");
    let mut current = session.clone();
    for attempt in 0..2 {
        let response = pd_headers(client.get(&url), &current, version)
            .send()
            .await
            .map_err(|_| "network: falha de conexão com a carteira.".to_string())?;
        let status = response.status();
        if status.is_success() {
            return json_limited::<WalletResponse>(
                response,
                "unexpected: resposta da carteira em formato inesperado.",
            )
            .await;
        }
        if attempt == 0 && matches!(status.as_u16(), 400 | 401 | 403) {
            if let Ok(fresh) = riot::fetch_session().await {
                current = fresh;
                continue;
            }
        }
        return Err(http_error(status));
    }
    Err("auth_failed: não foi possível autenticar na Loja.".to_string())
}

/// Consulta única da Loja (sob demanda). `force=true` ignora o cache (refresh
/// manual). Somente leitura; nenhuma compra/escrita. Erros carregam um código
/// estável (dev_blocked/riot_client_closed/no_session/auth_failed/network/
/// unexpected) que o frontend traduz para mensagem localized.
#[tauri::command]
pub async fn store_snapshot(force: bool) -> Result<StoreSnapshot, String> {
    // Guarda dev: a Loja real só consulta no Dev Live (PONKAN_ENV=live). O Dev
    // Sandbox permanece isolado da rede/sessão reais (sem bypass por env).
    #[cfg(debug_assertions)]
    if !crate::dev_env::is_live() {
        return Err("dev_blocked: consultas reais da Loja desativadas neste ambiente dev.".into());
    }

    // Identidade da sessão atual (lockfile + entitlements). subject = PUUID.
    let session = riot::fetch_session().await.map_err(map_session_error)?;
    let subject = session
        .subject
        .clone()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "no_session: o Riot Client não identificou a conta conectada.".to_string())?;
    if uuid::Uuid::parse_str(&subject).is_err() {
        return Err("no_session: o Riot Client não identificou a conta conectada.".to_string());
    }

    // Dados locais do Riot Client (loopback): necessários também para o shard
    // compor a chave do cache. Nenhuma rede externa aqui.
    let creds = riot::lockfile().map_err(map_session_error)?;
    let local = riot::local_client()?;
    let region: RegionLocale = local_json(&local, &creds, "/riotclient/region-locale").await?;
    let shard = shard_for(&region.region);

    if !force {
        if let Some(cached) = cache_get(&subject, shard) {
            return Ok(cached);
        }
    }
    // Serializa consultas concorrentes (dedup); re-checa o cache após a porta.
    let _gate = FETCH_GATE.lock().await;
    if !force {
        if let Some(cached) = cache_get(&subject, shard) {
            return Ok(cached);
        }
    }

    let aliases: AliasesResponse =
        local_json(&local, &creds, "/player-account/aliases/v1/active").await?;

    let client = remote_client()?;
    let version = client_version(&client).await?;
    let storefront = fetch_storefront(&client, shard, &subject, &session, &version).await?;
    let wallet = fetch_wallet(&client, shard, &subject, &session, &version).await?;

    let daily = storefront
        .skins
        .as_ref()
        .map(normalize_daily)
        .unwrap_or(StorePanel { offers: vec![], remaining_seconds: 0 });
    let accessories = storefront
        .accessory
        .as_ref()
        .map(normalize_accessories)
        .unwrap_or(StorePanel { offers: vec![], remaining_seconds: 0 });
    let night_market = normalize_night(storefront.bonus.as_ref());

    let snapshot = StoreSnapshot {
        account: StoreAccount {
            riot_id: RiotId { name: aliases.game_name, tag: aliases.tag_line },
            region: region.region.to_uppercase(),
            shard: shard.to_string(),
        },
        balances: balances_from(&wallet),
        daily,
        accessories,
        night_market,
        fetched_at: now_ms(),
    };

    // Validade do cache: no máximo 60 s — saldos precisam refletir compras e
    // mudanças da conta; aberturas repetidas da Loja reutilizam o snapshot.
    let ttl = CACHE_TTL.min(Duration::from_secs(
        snapshot
            .daily
            .remaining_seconds
            .min(snapshot.accessories.remaining_seconds)
            .min(snapshot.night_market.remaining_seconds.unwrap_or(u64::MAX)),
    ));
    cache_put(subject, shard.to_string(), snapshot.clone(), now_ms() + ttl.as_millis() as u64);
    Ok(snapshot)
}

/// Traduz erros de sessão (mensagens seguras de riot.rs) para códigos estáveis.
fn map_session_error(e: String) -> String {
    if e.contains("Abra e entre") || e.contains("conectar ao Riot Client") {
        format!("riot_client_closed: {e}")
    } else if e.contains("autenticar") || e.contains("recusado") || e.contains("401") || e.contains("403") {
        format!("auth_failed: {e}")
    } else {
        format!("no_session: {e}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offer(id: &str, item_type: &str, item_id: &str, cost_uuid: &str, amount: u64) -> OfferRaw {
        OfferRaw {
            offer_id: id.into(),
            cost: HashMap::from([(cost_uuid.into(), amount)]),
            rewards: vec![Reward { item_type: item_type.into(), item_id: item_id.into() }],
        }
    }

    #[test]
    fn daily_maps_skin_level_and_vp_price() {
        let panel = SkinsPanel {
            offers: vec![offer("o1", ITEM_SKIN_LEVEL, "level-uuid", CURRENCY_VP, 1775)],
            remaining: 86_400,
        };
        let out = normalize_daily(&panel);
        assert_eq!(out.remaining_seconds, 86_400);
        assert_eq!(out.offers.len(), 1);
        assert_eq!(out.offers[0].kind, "skin");
        assert_eq!(out.offers[0].currency, "vp");
        assert_eq!(out.offers[0].price, 1775);
        assert_eq!(out.offers[0].item_uuid, "level-uuid");
        assert!(out.offers[0].discount.is_none());
    }

    #[test]
    fn accessories_use_kingdom_credits() {
        let store = AccessoryStore {
            offers: vec![AccessoryOfferRaw {
                offer: offer("a1", ITEM_BUDDY, "buddy-uuid", CURRENCY_KC, 7000),
            }],
            remaining: 604_800,
        };
        let out = normalize_accessories(&store);
        assert_eq!(out.offers[0].kind, "buddy");
        assert_eq!(out.offers[0].currency, "kingdom");
        assert_eq!(out.offers[0].price, 7000);
    }

    #[test]
    fn night_market_absent_is_unavailable_not_error() {
        let nm = normalize_night(None);
        assert!(!nm.available);
        assert!(nm.offers.is_empty());
        assert!(nm.remaining_seconds.is_none());
    }

    #[test]
    fn night_market_discount_and_original_price() {
        let bonus = BonusStore {
            offers: vec![BonusOfferRaw {
                offer: offer("n1", ITEM_SKIN_LEVEL, "lvl", CURRENCY_VP, 1775),
                discount_percent: 35,
                discount_costs: HashMap::from([(CURRENCY_VP.into(), 1153)]),
            }],
            remaining: 1_209_600,
        };
        let nm = normalize_night(Some(&bonus));
        assert!(nm.available);
        let o = &nm.offers[0];
        assert_eq!(o.price, 1153);
        assert_eq!(o.original_price, Some(1775));
        assert_eq!(o.discount, Some(35));
        assert_eq!(nm.remaining_seconds, Some(1_209_600));
    }

    #[test]
    fn wallet_balances_by_currency_uuid() {
        let wallet = WalletResponse {
            balances: HashMap::from([
                (CURRENCY_VP.into(), 5420),
                (CURRENCY_RP.into(), 180),
                (CURRENCY_KC.into(), 12750),
            ]),
        };
        let b = balances_from(&wallet);
        assert_eq!((b.vp, b.radianite, b.kingdom), (5420, 180, 12750));
    }

    #[test]
    fn missing_currency_yields_zero() {
        let b = balances_from(&WalletResponse { balances: HashMap::new() });
        assert_eq!((b.vp, b.radianite, b.kingdom), (0, 0, 0));
    }

    #[test]
    fn shard_mapping_for_regions() {
        assert_eq!(shard_for("br"), "na");
        assert_eq!(shard_for("latam"), "na");
        assert_eq!(shard_for("na"), "na");
        assert_eq!(shard_for("eu"), "eu");
        assert_eq!(shard_for("ap"), "ap");
        assert_eq!(shard_for("kr"), "kr");
    }

    #[test]
    fn kind_mapping_covers_accessory_types() {
        assert_eq!(map_kind(ITEM_SPRAY), "spray");
        assert_eq!(map_kind(ITEM_CARD), "card");
        assert_eq!(map_kind(ITEM_TITLE), "title");
        assert_eq!(map_kind(ITEM_SKIN_CHROMA), "skin");
    }

    #[test]
    fn offer_without_reward_or_cost_is_skipped() {
        let panel = SkinsPanel {
            offers: vec![
                OfferRaw { offer_id: "x".into(), cost: HashMap::new(), rewards: vec![] },
                offer("ok", ITEM_SKIN_LEVEL, "lvl", CURRENCY_VP, 100),
            ],
            remaining: 10,
        };
        let out = normalize_daily(&panel);
        assert_eq!(out.offers.len(), 1);
        assert_eq!(out.offers[0].offer_id, "ok");
    }

    #[test]
    fn storefront_parses_full_payload() {
        let json = serde_json::json!({
            "SkinsPanelLayout": {
                "SingleItemStoreOffers": [{
                    "OfferID": "d1",
                    "Cost": { CURRENCY_VP: 1775 },
                    "Rewards": [{ "ItemTypeID": ITEM_SKIN_LEVEL, "ItemID": "lvl-1" }]
                }],
                "SingleItemOffersRemainingDurationInSeconds": 3600
            },
            "AccessoryStore": {
                "AccessoryStoreOffers": [{
                    "Offer": {
                        "OfferID": "a1",
                        "Cost": { CURRENCY_KC: 7000 },
                        "Rewards": [{ "ItemTypeID": ITEM_TITLE, "ItemID": "title-1" }]
                    },
                    "ContractID": "c1"
                }],
                "AccessoryStoreRemainingDurationInSeconds": 7200
            }
        });
        let sf: StorefrontResponse = serde_json::from_value(json).unwrap();
        assert_eq!(normalize_daily(sf.skins.as_ref().unwrap()).offers.len(), 1);
        assert_eq!(normalize_accessories(sf.accessory.as_ref().unwrap()).offers[0].kind, "title");
        assert!(!normalize_night(sf.bonus.as_ref()).available);
    }

    #[test]
    fn client_version_format_is_validated() {
        assert!(valid_version("13.08.00.5689444"));
        assert!(valid_version("release-10.1_a"));
        assert!(!valid_version(""));
        assert!(!valid_version("bad version\r\nX-Injected: 1"));
        assert!(!valid_version(&"9".repeat(65)));
    }

    #[test]
    fn cache_is_scoped_by_subject_shard_and_expiry() {
        let snapshot = StoreSnapshot {
            account: StoreAccount {
                riot_id: RiotId { name: "N".into(), tag: "T".into() },
                region: "BR1".into(),
                shard: "na".into(),
            },
            balances: StoreBalances { vp: 0, radianite: 0, kingdom: 0 },
            daily: StorePanel { offers: vec![], remaining_seconds: 60 },
            accessories: StorePanel { offers: vec![], remaining_seconds: 60 },
            night_market: NightMarketPanel { available: false, offers: vec![], remaining_seconds: None },
            fetched_at: 0,
        };
        cache_put("subject-a".into(), "na".into(), snapshot.clone(), now_ms() + 60_000);
        assert!(cache_get("subject-a", "na").is_some());
        assert!(cache_get("subject-a", "eu").is_none());
        assert!(cache_get("subject-b", "na").is_none());
        cache_put("subject-a".into(), "na".into(), snapshot, now_ms().saturating_sub(1));
        assert!(cache_get("subject-a", "na").is_none());
    }
}
