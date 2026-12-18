//! Native code sharing. The is.gd destination is data, never navigated to.
use super::{decode, digest, import_at, make, profiles, Profile, MAX_CODE, R};
use reqwest::{redirect::Policy, Client, Url};
use serde::Deserialize;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, Instant},
};
use unicode_normalization::UnicodeNormalization;
use uuid::Uuid;
const CARRIER: &str = "https://github.com/";
const SYMBOLS: &[u8] = b"!@#$%*+-=";
const NETWORK: &str = "Não foi possível conectar ao is.gd. Tente novamente.";
const RATE: &str = "Limite do is.gd atingido. Aguarde um minuto.";
const BAD: &str = "Código de perfil inválido ou incompatível.";
const MISSING: &str = "Código não encontrado ou indisponível.";
static COOLDOWN: Mutex<Option<Instant>> = Mutex::new(None);
static CACHE: Mutex<Option<(String, String, String)>> = Mutex::new(None);
pub(super) fn name_part(name: &str) -> String {
    name.nfd()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
        .take(5)
        .collect()
}
fn valid_alias(a: &str) -> bool {
    (5..=30).contains(&a.len()) && a.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}
pub(super) fn format_code(name: &str, alias: &str, symbol: char) -> R<String> {
    if !valid_alias(alias) || !symbol.is_ascii() || !SYMBOLS.contains(&(symbol as u8)) {
        return Err(BAD.into());
    }
    let n = name_part(name);
    Ok(if n.is_empty() {
        format!("pkn!{alias}{symbol}")
    } else {
        format!("pkn.{n}!{alias}{symbol}")
    })
}
pub(super) fn parse_code(input: &str) -> R<&str> {
    if input.len() > 43 || !input.is_ascii() {
        return Err(BAD.into());
    }
    let (head, tail) = input.split_once('!').ok_or(BAD)?;
    if head != "pkn" {
        let n = head.strip_prefix("pkn.").ok_or(BAD)?;
        if n.is_empty() || n.len() > 5 || !n.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
        {
            return Err(BAD.into());
        }
    }
    let (alias, last) = tail.split_at(tail.len().checked_sub(1).ok_or(BAD)?);
    if !valid_alias(alias) || !SYMBOLS.contains(&last.as_bytes()[0]) {
        return Err(BAD.into());
    }
    Ok(alias)
}
pub(super) fn destination(payload: &str) -> R<String> {
    decode(payload)?;
    let url = format!("{CARRIER}#{payload}");
    if url.len() > 5000 {
        return Err("Perfil grande demais para compartilhar por código.".into());
    }
    Ok(url)
}
pub(super) fn destination_payload(url: &str) -> R<String> {
    // A carrier is not an authentication signal. The fragment is validated data,
    // never navigated to. Accept old one/two-component GitHub carriers without
    // embedding the original maintainer account in distributed code.
    let (carrier, payload) = url.split_once('#').ok_or(BAD)?;
    let path = carrier.strip_prefix("https://github.com/").ok_or(BAD)?;
    if !path.is_empty() {
        let parts: Vec<_> = path.split('/').collect();
        if parts.len() > 2
            || parts.iter().any(|p| {
                p.is_empty()
                    || p.len() > 100
                    || *p == "."
                    || *p == ".."
                    || !p
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
            })
        {
            return Err(BAD.into());
        }
    }
    decode(payload)?;
    Ok(payload.to_owned())
}
pub(super) fn local_payload(input: &str) -> R<Option<String>> {
    if input.starts_with("PKN1.") {
        decode(input)?;
        return Ok(Some(input.to_owned()));
    }
    if input.starts_with("ponkan://import/") || input.starts_with("ponkan-dev://import/") {
        let p = input.split_once("://import/").ok_or(BAD)?.1;
        decode(p)?;
        return Ok(Some(p.to_owned()));
    }
    if input.starts_with("https://") || input.starts_with("http://") {
        let u = Url::parse(input).map_err(|_| BAD)?;
        if u.host_str() == Some("is.gd")
            && u.scheme() == "https"
            && u.username().is_empty()
            && u.password().is_none()
            && u.port().is_none()
            && u.query().is_none()
            && u.fragment().is_none()
        {
            return Ok(None);
        }
        let p = u.fragment().ok_or(BAD)?;
        decode(p)?;
        return Ok(Some(p.to_owned()));
    }
    Ok(None)
}
fn extract_alias(input: &str) -> R<String> {
    if let Some(a) = input.strip_prefix("https://is.gd/") {
        if valid_alias(a) {
            return Ok(a.to_owned());
        }
        return Err(BAD.into());
    }
    if input.starts_with("pkn.") || input.starts_with("pkn!") {
        return Ok(parse_code(input)?.to_owned());
    }
    if valid_alias(input) {
        return Ok(input.to_owned());
    }
    Err(BAD.into())
}
fn check_cooldown() -> R<()> {
    if COOLDOWN
        .lock()
        .map_err(|_| NETWORK)?
        .is_some_and(|t| t.elapsed() < Duration::from_secs(60))
    {
        return Err(RATE.into());
    }
    Ok(())
}
fn rate_limit() -> String {
    if let Ok(mut t) = COOLDOWN.lock() {
        *t = Some(Instant::now());
    }
    RATE.into()
}
fn network_allowed() -> R<()> {
    // Dev Sandbox nunca cria links públicos reais no is.gd; o Dev Live
    // (PONKAN_ENV=live) é a ativação deliberada da rede real. Payloads PKN1
    // continuam importando offline em qualquer ambiente.
    #[cfg(debug_assertions)]
    if !crate::dev_env::is_live() {
        return Err(
            "Compartilhamento is.gd desativado no Dev Sandbox (use o Dev Live: npm run desktop:live)."
                .into(),
        );
    }
    Ok(())
}
fn client() -> R<Client> {
    Client::builder()
        .https_only(true)
        .redirect(Policy::none())
        .timeout(Duration::from_secs(15))
        .connect_timeout(Duration::from_secs(8))
        .user_agent("ponkan-profile-sharing/1")
        .build()
        .map_err(|_| NETWORK.into())
}
#[derive(Deserialize)]
struct Api {
    shorturl: Option<String>,
    url: Option<String>,
    errorcode: Option<u32>,
}
async fn response(mut r: reqwest::Response) -> R<Api> {
    let status = r.status();
    let mut raw = Vec::new();
    while let Some(chunk) = r.chunk().await.map_err(|_| NETWORK)? {
        if raw.len() + chunk.len() > 16384 {
            return Err(NETWORK.into());
        }
        raw.extend_from_slice(&chunk);
    }
    let data: Api = serde_json::from_slice(&raw).map_err(|_| {
        if status.as_u16() == 429 || status.as_u16() == 502 {
            rate_limit()
        } else {
            NETWORK.into()
        }
    })?;
    match data.errorcode {
        Some(3) => Err(rate_limit()),
        Some(1 | 2) => Err(MISSING.into()),
        Some(_) => Err(NETWORK.into()),
        None if !status.is_success() => Err(NETWORK.into()),
        None => Ok(data),
    }
}
async fn lookup(c: &Client, alias: &str) -> R<String> {
    if !valid_alias(alias) {
        return Err(BAD.into());
    }
    check_cooldown()?;
    let r = c
        .get("https://is.gd/forward.php")
        .query(&[("format", "json"), ("shorturl", alias)])
        .send()
        .await
        .map_err(|_| NETWORK)?;
    let u = response(r).await?.url.ok_or(BAD)?;
    destination_payload(&u)
}
fn cache_file_at(root: &Path, payload: &str) -> PathBuf {
    root.join("share-codes-v2")
        .join(format!("{}.txt", digest(payload.as_bytes())))
}
fn cached_at(root: &Path, payload: &str, name: &str) -> Option<String> {
    let s = fs::read_to_string(cache_file_at(root, payload)).ok()?;
    let a = parse_code(&s).ok()?;
    let symbol = s.chars().last()?;
    (format_code(name, a, symbol).ok()?.as_str() == s).then_some(s)
}
fn remember_at(root: &Path, payload: &str, code: &str) {
    let file = cache_file_at(root, payload);
    if let Some(parent) = file.parent() {
        if fs::create_dir_all(parent).is_ok() {
            let tmp = parent.join(format!("{}.tmp", Uuid::new_v4()));
            if fs::write(&tmp, code).is_ok() {
                let _ = fs::rename(&tmp, &file);
            }
            let _ = fs::remove_file(tmp);
        }
    }
}
fn cached(payload: &str, name: &str) -> Option<String> {
    cached_at(&profiles::data_root().ok()?, payload, name)
}
fn remember(payload: &str, code: &str) {
    if let Ok(root) = profiles::data_root() {
        remember_at(&root, payload, code);
    }
}

/// Link curto simulado do Dev Sandbox. Nunca é criado em produção/Dev Live.
#[cfg(any(debug_assertions, test))]
#[derive(serde::Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SandboxLink {
    alias: String,
    payload: String,
    url: String,
}

#[cfg(any(debug_assertions, test))]
fn sandbox_link_path(root: &Path, alias: &str) -> R<PathBuf> {
    if !valid_alias(alias) {
        return Err(BAD.into());
    }
    Ok(root
        .join("sandbox")
        .join("short-links")
        .join(format!("{alias}.json")))
}

#[cfg(any(debug_assertions, test))]
fn sandbox_alias(payload: &str) -> String {
    let h = digest(payload.as_bytes());
    format!("sbx{}", &h[..8])
}

#[cfg(any(debug_assertions, test))]
fn sandbox_symbol(payload: &str) -> char {
    let h = digest(payload.as_bytes());
    let n = u8::from_str_radix(&h[8..10], 16).unwrap_or(0) as usize;
    SYMBOLS[n % SYMBOLS.len()] as char
}

/// Publica no armazenamento simulado do sandbox e devolve o código curto
/// determinístico (`pkn.<nome>!<alias><símbolo>`), sem tocar na rede.
#[cfg(any(debug_assertions, test))]
pub(super) fn sandbox_publish_at(root: &Path, name: &str, payload: &str) -> R<String> {
    let alias = sandbox_alias(payload);
    let code = format_code(name, &alias, sandbox_symbol(payload))?;
    // `destination` valida o payload (decode) e o limite da URL transportadora.
    let url = destination(payload)?;
    let link = SandboxLink {
        alias: alias.clone(),
        payload: payload.to_owned(),
        url,
    };
    crate::trash::atomic_json(&sandbox_link_path(root, &alias)?, &link)?;
    remember_at(root, payload, &code);
    Ok(code)
}

/// Resolve um código curto no Dev Sandbox lendo apenas o armazenamento local.
/// Arquivo ausente ou ilegível equivale a alias inexistente no is.gd (MISSING).
#[cfg(any(debug_assertions, test))]
pub(super) fn sandbox_resolve_at(root: &Path, alias: &str) -> R<String> {
    let path = sandbox_link_path(root, alias)?;
    let raw = match fs::read(&path) {
        Ok(b) => b,
        Err(_) => return Err(MISSING.into()),
    };
    if raw.len() > 64 * 1024 {
        return Err(MISSING.into());
    }
    let link: SandboxLink = serde_json::from_slice(&raw).map_err(|_| MISSING)?;
    if link.alias != alias {
        return Err(MISSING.into());
    }
    let payload = destination_payload(&link.url)?;
    if payload != link.payload {
        return Err(BAD.into());
    }
    Ok(payload)
}
fn cache_scope() -> String {
    #[cfg(debug_assertions)]
    let env = if crate::dev_env::is_sandbox() {
        "sandbox"
    } else {
        "live"
    };
    #[cfg(not(debug_assertions))]
    let env = "release";
    let root = profiles::data_root()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    format!("{env}|{root}")
}

pub(crate) async fn generate(id: &str) -> R<String> {
    let payload = make(id)?;
    let profile = decode(&payload)?;
    let scope = cache_scope();
    if let Ok(g) = CACHE.lock() {
        if let Some((s, p, c)) = &*g {
            if s == &scope && p == &payload {
                return Ok(c.clone());
            }
        }
    }
    if let Some(code) = cached(&payload, &profile.name) {
        // Códigos simulados do sandbox (alias `sbx…`) só valem no sandbox;
        // em Dev Live/produção o cache é ignorado e um código real é criado.
        #[cfg(debug_assertions)]
        let sandbox_env = crate::dev_env::is_sandbox();
        #[cfg(not(debug_assertions))]
        let sandbox_env = false;
        let sandbox_code = parse_code(&code)
            .map(|a| a.starts_with("sbx"))
            .unwrap_or(false);
        if !sandbox_code || sandbox_env {
            return Ok(code);
        }
    }
    #[cfg(debug_assertions)]
    if crate::dev_env::is_sandbox() {
        let root = profiles::data_root()?;
        let code = sandbox_publish_at(&root, &profile.name, &payload)?;
        if let Ok(mut g) = CACHE.lock() {
            *g = Some((scope, payload, code.clone()));
        }
        return Ok(code);
    }
    let url = destination(&payload)?;
    network_allowed()?;
    check_cooldown()?;
    let c = client()?;
    // POST keeps the profile out of the request URL and preserves its fragment.
    let mut form = Url::parse("https://is.gd/create.php").map_err(|_| NETWORK)?;
    form.query_pairs_mut()
        .append_pair("format", "json")
        .append_pair("url", &url);
    let body = form.query().ok_or(NETWORK)?.to_owned();
    form.set_query(None);
    let r = c
        .post(form)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(body)
        .send()
        .await
        .map_err(|_| NETWORK)?;
    let short = response(r).await?.shorturl.ok_or(BAD)?;
    let alias = short.strip_prefix("https://is.gd/").ok_or(BAD)?;
    if !valid_alias(alias) {
        return Err(BAD.into());
    }
    // is.gd assigns a globally unique alias; check exact data before copying.
    if lookup(&c, alias).await? != payload {
        return Err(BAD.into());
    }
    let symbol = SYMBOLS[(Uuid::new_v4().as_bytes()[0] as usize) % SYMBOLS.len()] as char;
    let code = format_code(&profile.name, alias, symbol)?;
    remember(&payload, &code);
    if let Ok(mut g) = CACHE.lock() {
        *g = Some((scope, payload, code.clone()));
    }
    Ok(code)
}
pub(crate) async fn import(input: &str) -> R<Profile> {
    let input = input.trim();
    if input.is_empty() || input.len() > MAX_CODE + 512 {
        return Err(BAD.into());
    }
    let p = match local_payload(input)? {
        Some(p) => p,
        None => {
            #[cfg(debug_assertions)]
            let sandbox = crate::dev_env::is_sandbox();
            #[cfg(not(debug_assertions))]
            let sandbox = false;
            if sandbox {
                #[cfg(debug_assertions)]
                {
                    let alias = if input.starts_with("pkn.") || input.starts_with("pkn!") {
                        parse_code(input)?.to_owned()
                    } else {
                        extract_alias(input)?
                    };
                    let root = profiles::data_root()?;
                    sandbox_resolve_at(&root, &alias)?
                }
                #[cfg(not(debug_assertions))]
                unreachable!()
            } else {
                network_allowed()?;
                let alias = extract_alias(input)?;
                let c = client()?;
                lookup(&c, &alias).await?
            }
        }
    };
    // Same validated, deduplicating local import as the legacy protocol.
    import_at(&profiles::data_root()?, &decode(&p)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TempDir;
    use std::collections::BTreeMap;

    fn sample_payload() -> String {
        let share = super::super::Share {
            v: 1,
            name: "Sandbox".into(),
            author: None,
            description: None,
            settings: BTreeMap::from([(
                "general.mouse.sensitivity".to_string(),
                serde_json::json!(0.5),
            )]),
            video: BTreeMap::new(),
        };
        super::super::encode(&share).unwrap()
    }

    #[test]
    fn sandbox_publish_is_deterministic_and_resolves_without_network() {
        let tmp = TempDir::new("short-sandbox");
        let root = tmp.path();
        let payload = sample_payload();
        let alias = sandbox_alias(&payload);
        assert!(valid_alias(&alias));
        let code = sandbox_publish_at(root, "Sandbox", &payload).unwrap();
        assert_eq!(parse_code(&code).unwrap(), alias);
        // Gerar duas vezes é idempotente: mesmo código e arquivo reescrito atomicamente.
        assert_eq!(sandbox_publish_at(root, "Sandbox", &payload).unwrap(), code);
        let path = root
            .join("sandbox")
            .join("short-links")
            .join(format!("{alias}.json"));
        let raw = fs::read(&path).unwrap();
        let link: SandboxLink = serde_json::from_slice(&raw).unwrap();
        assert_eq!(link.alias, alias);
        assert_eq!(link.payload, payload);
        assert_eq!(link.url, destination(&payload).unwrap());
        // Resolução simulada lê o mesmo payload sem rede.
        assert_eq!(sandbox_resolve_at(root, &alias).unwrap(), payload);
        // Cache local gravado com o código gerado.
        assert_eq!(
            cached_at(root, &payload, "Sandbox").as_deref(),
            Some(code.as_str())
        );
        // Fluxo normal de importação a partir do payload resolvido.
        let profile = import_at(root, &decode(&payload).unwrap()).unwrap();
        assert_eq!(profile.shared, Some(true));
        assert_eq!(profile.portable, Some(true));
    }

    #[test]
    fn sandbox_missing_or_corrupt_link_fails_as_expected() {
        let tmp = TempDir::new("short-missing");
        let root = tmp.path();
        // Alias inexistente → MISSING (sem rede).
        assert_eq!(
            sandbox_resolve_at(root, "sbxdeadbeef").unwrap_err(),
            MISSING
        );
        // Alias inválido/path traversal → código inválido.
        assert_eq!(sandbox_resolve_at(root, "../evil").unwrap_err(), BAD);
        // Arquivo presente porém corrompido equivale a link indisponível → MISSING.
        let payload = sample_payload();
        let alias = sandbox_alias(&payload);
        let path = root
            .join("sandbox")
            .join("short-links")
            .join(format!("{alias}.json"));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, b"{not json").unwrap();
        assert_eq!(sandbox_resolve_at(root, &alias).unwrap_err(), MISSING);
        // JSON válido mas com payload divergente da URL → BAD (payload incoerente).
        let tampered = serde_json::json!({
            "alias": alias,
            "payload": "PKN1.divergente",
            "url": destination(&payload).unwrap()
        });
        fs::write(&path, serde_json::to_vec(&tampered).unwrap()).unwrap();
        assert_eq!(sandbox_resolve_at(root, &alias).unwrap_err(), BAD);
        // Alias do arquivo diferente do solicitado → MISSING (link inválido).
        let mismatched = serde_json::json!({
            "alias": "sbx00000000",
            "payload": payload,
            "url": destination(&payload).unwrap()
        });
        fs::write(&path, serde_json::to_vec(&mismatched).unwrap()).unwrap();
        assert_eq!(sandbox_resolve_at(root, &alias).unwrap_err(), MISSING);
    }

    #[test]
    fn invalid_or_absent_cache_is_not_reused() {
        let tmp = TempDir::new("short-cache");
        let root = tmp.path();
        let payload = sample_payload();
        // Sem cache → None.
        assert!(cached_at(root, &payload, "Sandbox").is_none());
        // Cache com código malformado (símbolo fora de SYMBOLS) → ignorado.
        remember_at(root, &payload, "pkn.Sandb!abcdeX");
        assert!(cached_at(root, &payload, "Sandbox").is_none());
        // Cache válido → reaproveitado.
        let code = sandbox_publish_at(root, "Sandbox", &payload).unwrap();
        assert_eq!(
            cached_at(root, &payload, "Sandbox").as_deref(),
            Some(code.as_str())
        );
    }

    #[test]
    fn sandbox_code_import_path_parses_short_code() {
        // O ramo sandbox de import aceita o código curto no formato pkn.<nome>!alias+símbolo.
        let tmp = TempDir::new("short-code");
        let root = tmp.path();
        let payload = sample_payload();
        let code = sandbox_publish_at(root, "Sandbox", &payload).unwrap();
        let alias = if code.starts_with("pkn.") || code.starts_with("pkn!") {
            parse_code(&code).unwrap().to_owned()
        } else {
            panic!("código inesperado: {code}");
        };
        assert_eq!(parse_code(&code).unwrap(), alias);
        assert_eq!(sandbox_resolve_at(root, &alias).unwrap(), payload);
    }
}
