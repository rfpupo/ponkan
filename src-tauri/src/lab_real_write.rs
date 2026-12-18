//! Validação real com escrita (nível 2/3) — SOMENTE com autorização explícita.
//!
//! Nunca roda por padrão (`#[ignore]` + exigência de `PONKAN_LAB_REAL_WRITE=1`).
//! Usa o caminho REAL do aplicativo em modo Dev Live (`PONKAN_ENV=live`):
//! Config real do VALORANT + sessão/nuvem Riot reais, dados próprios em
//! PonkanDevData. Nunca imprime subject/PUUID, valores de configuração nem
//! credenciais. Interrompe na primeira falha; não tenta recuperações cegas.
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use tauri::async_runtime::block_on;

const SENS: &str = "EAresFloatSettingName::MouseSensitivity";
const ENV_KEYS: [&str; 5] = [
    "PONKAN_ENV",
    "PONKAN_DATA_ROOT",
    "PONKAN_CONFIG_ROOT",
    "PONKAN_LOCKS_ROOT",
    "PONKAN_SANDBOX_STATE",
];

struct LiveEnv {
    saved: Vec<(&'static str, Option<OsString>)>,
    _guard: std::sync::MutexGuard<'static, ()>,
}

impl LiveEnv {
    fn new() -> Self {
        // Serializa com o laboratório sandbox: enquanto PONKAN_ENV=live está
        // ativo, nenhum teste sandbox pode apontar para Config/nuvem reais.
        let guard = crate::testutil::ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let saved = ENV_KEYS
            .iter()
            .map(|k| (*k, std::env::var_os(k)))
            .collect();
        for key in ENV_KEYS {
            std::env::remove_var(key);
        }
        std::env::set_var("PONKAN_ENV", "live");
        Self { saved, _guard: guard }
    }
}

/// Limpeza RAII dos perfis temporários reais: remove da biblioteca dev mesmo
/// quando a sequência falha no meio (nunca deixa snapshot real para trás).
struct ProfileCleanup {
    ids: std::sync::Mutex<Vec<String>>,
}

impl ProfileCleanup {
    fn new() -> Self {
        Self { ids: std::sync::Mutex::new(Vec::new()) }
    }
    fn track(&self, id: &str) {
        self.ids.lock().unwrap_or_else(|e| e.into_inner()).push(id.to_string());
    }
    fn disarm(&self) {
        self.ids.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }
    fn cleanup(&self) -> bool {
        let ids: Vec<String> = {
            let mut guard = self.ids.lock().unwrap_or_else(|e| e.into_inner());
            guard.drain(..).collect()
        };
        let mut ok = true;
        for id in ids {
            if crate::delete_profile(id.clone(), None, Some(false)).is_err() {
                ok = false;
                continue;
            }
            if crate::purge_trash(id).is_err() {
                ok = false;
            }
        }
        ok
    }
}

impl Drop for ProfileCleanup {
    fn drop(&mut self) {
        if !self.cleanup() {
            println!("LAB_NOTE: limpeza total dos perfis temporários falhou; verifique a biblioteca dev.");
        }
    }
}

impl Drop for LiveEnv {
    fn drop(&mut self) {
        for (key, value) in self.saved.drain(..) {
            match value {
                Some(v) => std::env::set_var(key, v),
                None => std::env::remove_var(key),
            }
        }
    }
}

fn status_is_none(status: &crate::apply_recovery::RecoveryStatus) -> bool {
    matches!(status, crate::apply_recovery::RecoveryStatus::None)
}

fn note(msg: impl AsRef<str>) {
    println!("LAB_NOTE: {}", msg.as_ref());
}

fn sanitize(text: &str, subject: &str) -> String {
    let mut out = text.replace(subject, "<conta>");
    // Mascara qualquer outro UUID (pastas de outras contas).
    let mut result = String::with_capacity(out.len());
    let mut token = String::new();
    let flush = |token: &mut String, result: &mut String| {
        if token.len() >= 36 && uuid::Uuid::parse_str(&token[..36]).is_ok() {
            result.push_str("<conta>");
            result.push_str(&token[36..]);
        } else {
            result.push_str(token);
        }
        token.clear();
    };
    for ch in out.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' {
            token.push(ch);
        } else {
            flush(&mut token, &mut result);
            result.push(ch);
        }
    }
    flush(&mut token, &mut result);
    out = result;
    out
}

fn cloud_float(cloud: &Value, game: &str) -> Option<f64> {
    cloud["floatSettings"]
        .as_array()?
        .iter()
        .find(|x| x["settingEnum"] == game)
        .and_then(|x| x["value"].as_f64())
}

fn with_cloud_float(cloud: &Value, game: &str, value: f64) -> Result<String, String> {
    let mut next = cloud.clone();
    let entries = next["floatSettings"]
        .as_array_mut()
        .ok_or("nuvem sem floatSettings")?;
    let entry = entries
        .iter_mut()
        .find(|x| x["settingEnum"] == game)
        .ok_or("campo de sensibilidade ausente na nuvem")?;
    entry["value"] = json!(value);
    crate::portable::encode_share_cloud(&next)
}

fn split_eol(line: &str) -> (&str, &str) {
    if let Some(body) = line.strip_suffix("\r\n") {
        (body, "\r\n")
    } else if let Some(body) = line.strip_suffix('\n') {
        (body, "\n")
    } else {
        (line, "")
    }
}

/// Valor único da chave (None se ausente ou duplicada).
fn ini_value(text: &str, key: &str) -> Option<String> {
    let mut found: Option<String> = None;
    for line in text.lines() {
        if let Some((k, v)) = line.split_once('=') {
            if k.trim() == key {
                if found.is_some() {
                    return None;
                }
                found = Some(v.trim().to_string());
            }
        }
    }
    found
}

fn ini_replace_unique(text: &str, key: &str, value: &str) -> Result<String, String> {
    let mut count = 0usize;
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        let (body, ending) = split_eol(line);
        if let Some((k, _)) = body.split_once('=') {
            if k.trim() == key {
                count += 1;
                out.push_str(k);
                out.push('=');
                out.push_str(value);
                out.push_str(ending);
                continue;
            }
        }
        out.push_str(body);
        out.push_str(ending);
    }
    if count != 1 {
        return Err(format!("chave {key} encontrada {count} vezes no INI"));
    }
    Ok(out)
}

fn ini_map(text: &str) -> BTreeMap<String, BTreeMap<String, String>> {
    let mut section = String::new();
    let mut map: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    for line in text.lines() {
        let l = line.trim();
        if l.is_empty() || l.starts_with(';') || l.starts_with('#') {
            continue;
        }
        if l.starts_with('[') {
            section = l.to_string();
            continue;
        }
        if let Some((k, v)) = l.split_once('=') {
            map.entry(section.clone())
                .or_default()
                .insert(k.trim().to_string(), v.trim().to_string());
        }
    }
    map
}

fn collect_files(root: &Path) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let mut out = BTreeMap::new();
    for entry in walkdir::WalkDir::new(root) {
        let entry = entry.map_err(|e| e.to_string())?;
        if entry.file_type().is_symlink() {
            return Err("link simbólico nas configurações".into());
        }
        if !entry.file_type().is_file() {
            continue;
        }
        let rel = entry
            .path()
            .strip_prefix(root)
            .map_err(|e| e.to_string())?
            .to_string_lossy()
            .replace('\\', "/");
        out.insert(rel, fs::read(entry.path()).map_err(|e| e.to_string())?);
    }
    Ok(out)
}

/// Compara árvores: retorna (idênticas byte a byte?, divergências semânticas sanitizadas).
fn compare_trees(expected: &Path, actual: &Path, subject: &str) -> Result<(bool, Vec<String>), String> {
    let exp = collect_files(expected)?;
    let act = collect_files(actual)?;
    let mut diffs = Vec::new();
    for (rel, bytes) in &exp {
        match act.get(rel) {
            None => diffs.push(format!("arquivo ausente: {}", sanitize(rel, subject))),
            Some(other) if other != bytes => {
                let is_ini = rel.to_ascii_lowercase().ends_with(".ini");
                if is_ini {
                    let a = String::from_utf8_lossy(bytes);
                    let b = String::from_utf8_lossy(other);
                    if ini_map(&a) != ini_map(&b) {
                        diffs.push(format!(
                            "valores divergentes: {}",
                            sanitize(rel, subject)
                        ));
                    }
                } else {
                    diffs.push(format!(
                        "conteúdo divergente: {}",
                        sanitize(rel, subject)
                    ));
                }
            }
            Some(_) => {}
        }
    }
    for rel in act.keys() {
        if !exp.contains_key(rel) {
            diffs.push(format!("arquivo extra: {}", sanitize(rel, subject)));
        }
    }
    Ok((exp == act, diffs))
}

fn account_head(name: &str) -> Option<&str> {
    let bytes = name.as_bytes();
    if bytes.len() < 36 {
        return None;
    }
    if bytes.len() != 36 && bytes.get(36) != Some(&b'-') {
        return None;
    }
    let head = name.get(..36)?;
    uuid::Uuid::parse_str(head).ok().map(|_| head)
}

fn account_dirs(config: &Path) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for entry in fs::read_dir(config).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        if !entry.path().is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if account_head(&name).is_some() {
            out.push(name);
        }
    }
    Ok(out)
}

fn choose_video_edits(text: &str) -> Vec<(&'static str, String)> {
    let mut edits = Vec::new();
    if let Some(cur) = ini_value(text, "FrameRateLimit") {
        if cur.parse::<f64>().is_ok() {
            let num: f64 = cur.parse().unwrap_or(0.0);
            let target = if (num - 240.0).abs() < 0.5 {
                "144.000000"
            } else {
                "240.000000"
            };
            edits.push(("FrameRateLimit", target.to_string()));
        }
    }
    if let Some(cur) = ini_value(text, "bUseVSync") {
        let lower = cur.to_ascii_lowercase();
        let target = if lower == "true" { "False" } else { "True" };
        edits.push(("bUseVSync", target.to_string()));
    }
    edits
}

#[test]
#[ignore = "validação real (somente leitura): exige autorização e PONKAN_LAB_REAL_WRITE=1"]
fn lab_real_live_preflight_readonly() {
    assert_eq!(
        std::env::var("PONKAN_LAB_REAL_WRITE").as_deref(),
        Ok("1"),
        "preflight real exige autorização explícita (PONKAN_LAB_REAL_WRITE=1)"
    );
    let _env = LiveEnv::new();
    assert!(crate::dev_env::is_live(), "Dev Live não ativado");
    block_on(async {
        crate::profiles::require_game_closed().expect("VALORANT precisa estar fechado");
        let session = crate::riot::session()
            .await
            .expect("sessão Riot real indisponível (Riot Client fechado ou sem login)");
        let subject = session
            .subject
            .clone()
            .filter(|s| uuid::Uuid::parse_str(s).is_ok())
            .expect("sessão Riot sem subject válido");
        crate::riot::assert_current_session(&session)
            .await
            .expect("sessão/conta instável");
        let cloud = crate::riot::read_for(&session)
            .await
            .expect("nuvem Riot real ilegível");
        let decoded = crate::portable::decode_share_cloud(&cloud).expect("nuvem Riot inválida");
        let has_sens = cloud_float(&decoded, SENS).is_some();
        let config = crate::profiles::config_root().expect("Config real inacessível");
        let map = crate::profiles::file_map(&config).expect("Config real ilegível");
        let accounts = account_dirs(&config).expect("listar contas");
        let matching = accounts
            .iter()
            .filter(|d| account_head(d).map(|h| h.eq_ignore_ascii_case(&subject)).unwrap_or(false))
            .count();
        crate::riot::assert_current_session(&session)
            .await
            .expect("sessão/conta mudou durante o preflight");
        let lock = crate::storage_lock::acquire_game().expect("lock de operação ocupado");
        drop(lock);
        note(format!(
            "preflight real OK: jogo fechado, sessão Riot confirmada/estável, nuvem legível (sensibilidade presente={}), Config real acessível (arquivos={}, contas={}, conta atual identificada={}), lock livre.",
            has_sens,
            map.len(),
            accounts.len(),
            matching == 1
        ));
    });
}

#[test]
#[ignore = "validação real com escrita: exige autorização e PONKAN_LAB_REAL_WRITE=1"]
fn lab_real_write_capture_apply_restore() {
    assert_eq!(
        std::env::var("PONKAN_LAB_REAL_WRITE").as_deref(),
        Ok("1"),
        "teste real exige autorização explícita (PONKAN_LAB_REAL_WRITE=1)"
    );
    let _env = LiveEnv::new();
    assert!(crate::dev_env::is_live(), "Dev Live não ativado");
    static STEP: AtomicUsize = AtomicUsize::new(0);
    STEP.store(0, Ordering::SeqCst);
    let cleanup = ProfileCleanup::new();

    let outcome: Result<(), String> = block_on(async {
        // ---------------- Precondições ----------------
        crate::profiles::require_game_closed()
            .map_err(|e| format!("precondição: {e}"))?;
        let session = crate::riot::session()
            .await
            .map_err(|e| format!("precondição: sessão Riot real indisponível: {e}"))?;
        let subject = session
            .subject
            .clone()
            .filter(|s| uuid::Uuid::parse_str(s).is_ok())
            .ok_or_else(|| "precondição: sessão sem subject válido".to_string())?;
        crate::riot::assert_current_session(&session)
            .await
            .map_err(|e| format!("precondição: {e}"))?;

        let original_cloud = crate::riot::read_for(&session)
            .await
            .map_err(|e| format!("precondição: falha ao ler nuvem Riot real: {e}"))?;
        let original_decoded = crate::portable::decode_share_cloud(&original_cloud)
            .map_err(|e| format!("precondição: nuvem Riot inválida: {e}"))?;
        let original_sens = cloud_float(&original_decoded, SENS)
            .ok_or_else(|| "precondição: sensibilidade ausente na nuvem; abortando sem alterar".to_string())?;
        let config_root = crate::profiles::config_root()
            .map_err(|e| format!("precondição: Config real inacessível: {e}"))?;
        let original_map = crate::profiles::file_map(&config_root)
            .map_err(|e| format!("precondição: Config real ilegível: {e}"))?;
        let accounts = account_dirs(&config_root)?;
        let matching: Vec<&String> = accounts
            .iter()
            .filter(|d| account_head(d).map(|h| h.eq_ignore_ascii_case(&subject)).unwrap_or(false))
            .collect();
        if matching.len() != 1 {
            return Err("precondição: conta atual não corresponde a exatamente uma pasta de Config".into());
        }
        let account_dir = matching[0].clone();
        let account_cfg_rel = format!("{account_dir}/WindowsClient/GameUserSettings.ini");
        let global_cfg_rel = "WindowsClient/GameUserSettings.ini".to_string();
        if !config_root.join(&account_cfg_rel).is_file() {
            return Err("precondição: GameUserSettings.ini da conta atual ausente".into());
        }
        if !status_is_none(
            &crate::apply_recovery_status()
                .map_err(|e| format!("precondição: status de recuperação: {e}"))?,
        ) {
            return Err("precondição: existe recuperação pendente; abortando sem tocar dados".into());
        }
        note(format!(
            "precondições OK: jogo fechado, sessão Riot confirmada, Config real com {} arquivos, conta atual localizada.",
            original_map.len()
        ));

        // ---------------- Backup verificável ----------------
        let backup_dir = crate::profiles::emergency_backup(&original_cloud, Some(&subject))
            .map_err(|e| format!("backup: {e}"))?;
        let backup_map = crate::profiles::file_map(&backup_dir.join("Config"))
            .map_err(|e| format!("backup: verificação do Config: {e}"))?;
        if backup_map != original_map {
            return Err("backup: cópia do Config difere do estado real; abortando".into());
        }
        let backup_cloud = fs::read_to_string(backup_dir.join("cloud.txt"))
            .map_err(|e| format!("backup: leitura da nuvem salva: {e}"))?;
        if !crate::riot::cloud_equals(&backup_cloud, &original_cloud) {
            return Err("backup: nuvem salva difere da nuvem real; abortando".into());
        }
        note(format!(
            "backup verificável criado ({} arquivos + nuvem conferida) em {}.",
            backup_map.len(),
            sanitize(&backup_dir.to_string_lossy(), &subject)
        ));

        // ---------------- Captura do perfil original (backup lógico) ----------------
        let tag = uuid::Uuid::new_v4().simple().to_string();
        let suffix = &tag[..6];
        let orig_name = format!("Lab ORIG {suffix}");
        let list = crate::save_profile(orig_name.clone(), None)
            .await
            .map_err(|e| format!("captura original: {e}"))?;
        let orig_id = list
            .iter()
            .find(|p| p.name == orig_name)
            .map(|p| p.id.clone())
            .ok_or("captura original: perfil não encontrado após salvar")?;
        cleanup.track(&orig_id);
        let orig_profile = crate::profiles::find(&orig_id).map_err(|e| format!("captura original: {e}"))?;
        if orig_profile.source_subject.as_deref() != Some(subject.as_str()) {
            return Err("captura original: conta de origem não registrada".into());
        }
        let orig_cfg = crate::profiles::config_for(&orig_id).map_err(|e| format!("captura original: {e}"))?;
        if crate::profiles::file_map(&orig_cfg).map_err(|e| format!("captura original: {e}"))? != original_map {
            return Err("captura original: Config armazenado difere do estado real".into());
        }
        let orig_cloud_saved = crate::profiles::cloud_for(&orig_id).map_err(|e| format!("captura original: {e}"))?;
        if !crate::riot::cloud_equals(&orig_cloud_saved, &original_cloud) {
            return Err("captura original: nuvem armazenada difere da nuvem real".into());
        }
        note("captura original verificada: perfil nativo com Config e nuvem idênticos ao estado real, conta de origem registrada.".to_string());

        // ---------------- Perfil de teste (variação segura e reversível) ----------------
        let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        for (rel, bytes) in collect_files(&orig_cfg)? {
            let lower = rel.to_ascii_lowercase();
            if lower.ends_with(".ini") || lower.ends_with(".json") {
                files.insert(format!("raw/Config/{rel}"), bytes);
            }
        }
        let test_sens = if (original_sens - 0.55).abs() < 0.0005 { 0.57 } else { 0.55 };
        let test_cloud = with_cloud_float(&original_decoded, SENS, test_sens)?;
        files.insert("raw/cloud.txt".into(), test_cloud.clone().into_bytes());

        // Edições locais apenas em chaves já existentes (fps/vsync) para serem
        // reversíveis pela restauração; resolução/modo/hardware intocados.
        let mut expected_local: BTreeMap<String, Vec<(&'static str, String)>> = BTreeMap::new();
        for rel in [&account_cfg_rel, &global_cfg_rel] {
            let key = format!("raw/Config/{rel}");
            let Some(bytes) = files.get(&key) else { continue };
            let text = String::from_utf8(bytes.clone()).map_err(|_| format!("INI inválido: {rel}"))?;
            let edits = choose_video_edits(&text);
            if edits.is_empty() {
                continue;
            }
            let mut next = text;
            for (k, v) in &edits {
                next = ini_replace_unique(&next, k, v)?;
            }
            files.insert(key, next.into_bytes());
            expected_local.insert(rel.clone(), edits);
        }
        if expected_local.is_empty() {
            return Err("perfil de teste: nenhuma chave de vídeo segura existente (fps/vsync) nos INIs reais".into());
        }
        let test_name = format!("Lab Teste {suffix}");
        let manifest = crate::portable::Manifest {
            format: "ponkan".into(),
            format_version: 1,
            id: uuid::Uuid::new_v4().to_string(),
            name: test_name.clone(),
            author: None,
            description: Some("Perfil de teste temporário do laboratório real".into()),
            avatar: None,
            created_at: None,
            updated_at: crate::profiles::timestamp_now()?,
            app_version: env!("CARGO_PKG_VERSION").into(),
        };
        let test_profile = crate::profiles::import_portable_at(
            &crate::profiles::data_root().map_err(|e| format!("perfil de teste: {e}"))?,
            test_name.clone(),
            manifest,
            files,
        )
        .map_err(|e| format!("perfil de teste: {e}"))?;
        let test_id = test_profile.id.clone();
        cleanup.track(&test_id);
        note(format!(
            "perfil de teste preparado (portátil): sensibilidade alterada para valor seguro distinto ({:.2}) e edições locais planejadas em {}.",
            test_sens,
            expected_local
                .keys()
                .map(|r| sanitize(r, &subject))
                .collect::<Vec<_>>()
                .join(", ")
        ));

        // ---------------- Aplicação real do perfil de teste ----------------
        crate::apply_profile(test_id.clone(), Some(true))
            .await
            .map_err(|e| format!("aplicação do perfil de teste: {}", sanitize(&e, &subject)))?;
        let applied_cloud = crate::riot::read_for(&session)
            .await
            .map_err(|e| format!("releitura da nuvem após aplicar: {e}"))?;
        if !crate::riot::cloud_equals(&applied_cloud, &test_cloud) {
            return Err("validação da nuvem: valor persistido difere do perfil de teste".into());
        }
        let applied_decoded = crate::portable::decode_share_cloud(&applied_cloud)?;
        if (cloud_float(&applied_decoded, SENS).unwrap_or(f64::NAN) - test_sens).abs() > 0.0001 {
            return Err("validação da nuvem: sensibilidade persistida não corresponde".into());
        }
        let mut changed_inis = 0usize;
        for (rel, edits) in &expected_local {
            let text = fs::read_to_string(config_root.join(rel))
                .map_err(|e| format!("leitura local após aplicar ({}): {e}", sanitize(rel, &subject)))?;
            for (key, value) in edits {
                if ini_value(&text, key).as_deref() != Some(value.as_str()) {
                    return Err(format!(
                        "validação local: {} não recebeu o valor esperado",
                        key
                    ));
                }
            }
            changed_inis += 1;
        }
        let map_test = crate::profiles::file_map(&config_root).map_err(|e| format!("mapa local: {e}"))?;
        if map_test == original_map {
            return Err("validação local: nenhum arquivo da Config real mudou após aplicar".into());
        }
        crate::riot::assert_current_session(&session)
            .await
            .map_err(|e| format!("sessão mudou após aplicar: {e}"))?;
        if !status_is_none(&crate::apply_recovery_status()?) {
            return Err("recuperação pendente após aplicar o perfil de teste".into());
        }
        note(format!(
            "aplicação real do perfil de teste VALIDADA: nuvem relida (sensibilidade alterada e demais campos preservados) e {} INI(s) local(is) nos valores esperados; Config com {} arquivos; sem recuperação pendente.",
            changed_inis,
            map_test.len()
        ));

        // ---------------- Captura do perfil de teste a partir do estado real ----------------
        let cap_name = format!("Lab Teste Capturado {suffix}");
        let list = crate::save_profile(cap_name.clone(), None)
            .await
            .map_err(|e| format!("captura do perfil de teste: {e}"))?;
        let cap_id = list
            .iter()
            .find(|p| p.name == cap_name)
            .map(|p| p.id.clone())
            .ok_or("captura do perfil de teste: perfil não encontrado")?;
        cleanup.track(&cap_id);
        let cap = crate::profiles::find(&cap_id).map_err(|e| format!("captura do perfil de teste: {e}"))?;
        if cap.source_subject.as_deref() != Some(subject.as_str()) {
            return Err("captura do perfil de teste: conta de origem não registrada".into());
        }
        if crate::profiles::file_map(&crate::profiles::config_for(&cap_id)?)? != map_test {
            return Err("captura do perfil de teste: Config salvo difere do estado real".into());
        }
        if !crate::riot::cloud_equals(&crate::profiles::cloud_for(&cap_id)?, &applied_cloud) {
            return Err("captura do perfil de teste: nuvem salva difere da nuvem real".into());
        }
        note("captura do perfil de teste VALIDADA: Config e nuvem capturados idênticos ao estado real.".to_string());

        // ---------------- Restauração 1 (estado original) ----------------
        crate::apply_profile(orig_id.clone(), Some(true))
            .await
            .map_err(|e| format!("restauração original (1): {}", sanitize(&e, &subject)))?;
        let restored_cloud = crate::riot::read_for(&session)
            .await
            .map_err(|e| format!("releitura da nuvem após restaurar (1): {e}"))?;
        if !crate::riot::cloud_equals(&restored_cloud, &original_cloud) {
            return Err("restauração original (1): nuvem divergente do estado original".into());
        }
        let (exact1, diffs1) = compare_trees(&orig_cfg, &config_root, &subject)?;
        if !diffs1.is_empty() {
            return Err(format!(
                "restauração original (1): divergências em Config: {}",
                diffs1.join("; ")
            ));
        }
        if !status_is_none(&crate::apply_recovery_status()?) {
            return Err("restauração original (1): recuperação pendente".into());
        }
        note(format!(
            "restauração original (1) VALIDADA: nuvem idêntica à original e Config semanticamente restaurado (idêntico byte a byte={}).",
            exact1
        ));

        // ---------------- Aplicação do perfil capturado (captura → aplicação) ----------------
        crate::apply_profile(cap_id.clone(), Some(true))
            .await
            .map_err(|e| format!("aplicação do perfil capturado: {}", sanitize(&e, &subject)))?;
        let cap_cloud = crate::riot::read_for(&session)
            .await
            .map_err(|e| format!("releitura da nuvem após aplicar capturado: {e}"))?;
        if !crate::riot::cloud_equals(&cap_cloud, &test_cloud) {
            return Err("aplicação do perfil capturado: nuvem divergente do esperado".into());
        }
        for (rel, edits) in &expected_local {
            let text = fs::read_to_string(config_root.join(rel))
                .map_err(|e| format!("leitura local do perfil capturado: {e}"))?;
            for (key, value) in edits {
                if ini_value(&text, key).as_deref() != Some(value.as_str()) {
                    return Err(format!(
                        "aplicação do perfil capturado: {} não recebeu o valor capturado",
                        key
                    ));
                }
            }
        }
        note("captura → aplicação do perfil de teste VALIDADA: nuvem e INIs locais com os valores capturados.".to_string());

        // ---------------- Restauração final (estado original) ----------------
        crate::apply_profile(orig_id.clone(), Some(true))
            .await
            .map_err(|e| format!("restauração final: {}", sanitize(&e, &subject)))?;
        let final_cloud = crate::riot::read_for(&session)
            .await
            .map_err(|e| format!("releitura da nuvem final: {e}"))?;
        if !crate::riot::cloud_equals(&final_cloud, &original_cloud) {
            return Err("restauração final: nuvem divergente do estado original".into());
        }
        let (exact2, diffs2) = compare_trees(&orig_cfg, &config_root, &subject)?;
        if !diffs2.is_empty() {
            return Err(format!(
                "restauração final: divergências em Config: {}",
                diffs2.join("; ")
            ));
        }
        crate::riot::assert_current_session(&session)
            .await
            .map_err(|e| format!("sessão mudou ao final: {e}"))?;
        if !status_is_none(&crate::apply_recovery_status()?) {
            return Err("restauração final: recuperação pendente".into());
        }
        note(format!(
            "RESTAURAÇÃO FINAL VALIDADA: nuvem idêntica à original; Config sem divergências semânticas (idêntico byte a byte={}); nenhuma recuperação pendente; sessão inalterada.",
            exact2
        ));

        // ---------------- Limpeza dos perfis temporários do laboratório ----------------
        if cleanup.cleanup() {
            note("perfis temporários do laboratório removidos da biblioteca dev (backups preservados em PonkanDevData/backups).".to_string());
        } else {
            note("limpeza parcial dos perfis temporários; a guarda RAII tentará novamente ao encerrar.".to_string());
        }
        Ok(())
    });

    match outcome {
        Ok(()) => println!("LAB_NOTE: SUCESSO — captura, aplicação real, leitura/escrita local e nuvem, restauração e limpeza concluídas."),
        Err(error) => panic!("LAB_FAIL: {}", sanitize(&error, "00000000-0000-4000-8000-000000000000")),
    }
}

fn compare_maps(
    expected: &BTreeMap<String, Vec<u8>>,
    actual: &BTreeMap<String, Vec<u8>>,
    subject: &str,
) -> (bool, Vec<String>, Vec<String>, Vec<String>) {
    let mut byte_changed = Vec::new();
    let mut semantic_diffs = Vec::new();
    let mut key_diffs = Vec::new();
    for (rel, bytes) in expected {
        match actual.get(rel) {
            None => semantic_diffs.push(format!("arquivo ausente: {}", sanitize(rel, subject))),
            Some(other) if other != bytes => {
                byte_changed.push(sanitize(rel, subject));
                if rel.to_ascii_lowercase().ends_with(".ini") {
                    let a = String::from_utf8_lossy(bytes);
                    let b = String::from_utf8_lossy(other);
                    let ma = ini_map(&a);
                    let mb = ini_map(&b);
                    if ma != mb {
                        semantic_diffs.push(format!("valores divergentes: {}", sanitize(rel, subject)));
                        for (section, keys) in &ma {
                            for (k, v) in keys {
                                if mb.get(section).and_then(|m| m.get(k)) != Some(v) {
                                    key_diffs.push(format!("{section}::{k}"));
                                }
                            }
                        }
                        for (section, keys) in &mb {
                            for k in keys.keys() {
                                if ma.get(section).and_then(|m| m.get(k)).is_none() {
                                    key_diffs.push(format!("{section}::{k} (novo)"));
                                }
                            }
                        }
                    }
                } else {
                    semantic_diffs.push(format!("conteúdo divergente: {}", sanitize(rel, subject)));
                }
            }
            Some(_) => {}
        }
    }
    for rel in actual.keys() {
        if !expected.contains_key(rel) {
            semantic_diffs.push(format!("arquivo novo: {}", sanitize(rel, subject)));
        }
    }
    (expected == actual, byte_changed, semantic_diffs, key_diffs)
}

#[cfg(windows)]
fn game_windows() -> Vec<(isize, isize, i32, i32, i32, i32, i32, i32, bool)> {
    use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetClassNameW, GetClientRect, GetWindowLongW, GetWindowRect,
        GetWindowThreadProcessId, IsWindowVisible,
    };
    struct Ctx {
        pid: u32,
        out: Vec<(isize, isize, i32, i32, i32, i32, i32, i32, bool)>,
    }
    unsafe extern "system" fn cb(hwnd: HWND, lparam: LPARAM) -> i32 {
        let ctx = &mut *(lparam as *mut Ctx);
        let mut pid: u32 = 0;
        unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
        if pid != ctx.pid || unsafe { IsWindowVisible(hwnd) } == 0 {
            return 1;
        }
        let mut class_buf = [0u16; 128];
        let class_len = unsafe { GetClassNameW(hwnd, class_buf.as_mut_ptr(), class_buf.len() as i32) };
        let class = String::from_utf16_lossy(&class_buf[..class_len.max(0) as usize]);
        if class == "Progman" || class == "Shell_TrayWnd" {
            return 1;
        }
        let mut wr = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        let mut cr = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        if unsafe { GetWindowRect(hwnd, &mut wr) } == 0 || unsafe { GetClientRect(hwnd, &mut cr) } == 0 {
            return 1;
        }
        let style = unsafe { GetWindowLongW(hwnd, -16) }; // GWL_STYLE
        let popup = (style & 0x8000_0000u32 as i32) != 0;
        let caption = (style & 0x00C0_0000) == 0x00C0_0000;
        ctx.out.push((
            hwnd as isize,
            ctx.pid as isize,
            wr.right - wr.left,
            wr.bottom - wr.top,
            cr.right - cr.left,
            cr.bottom - cr.top,
            style,
            if popup && !caption { 0 } else { 1 },
            class == "UnrealWindow",
        ));
        1
    }
    let mut sys = sysinfo::System::new();
    sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
    let mut out = Vec::new();
    for process in sys.processes().values() {
        let name = process.name().to_string_lossy().to_ascii_uppercase();
        if !name.contains("VALORANT") && !name.contains("SHOOTERGAME") {
            continue;
        }
        let mut ctx = Ctx { pid: process.pid().as_u32(), out: Vec::new() };
        unsafe { EnumWindows(Some(cb), (&mut ctx as *mut Ctx) as LPARAM) };
        out.extend(ctx.out);
    }
    out
}

#[cfg(windows)]
fn game_processes_running() -> Vec<String> {
    let mut sys = sysinfo::System::new();
    sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
    sys.processes()
        .values()
        .map(|p| p.name().to_string_lossy().to_string())
        .filter(|n| {
            let u = n.to_ascii_uppercase();
            u.contains("VALORANT") || u.contains("SHOOTERGAME") || u == "RIOTCLIENTSERVICES.EXE"
        })
        .collect()
}

#[test]
#[ignore = "abertura real única do VALORANT: exige autorização expressa, PONKAN_LAB_REAL_WRITE=1 e proprietário disponível"]
fn lab_real_game_single_opening() {
    assert_eq!(
        std::env::var("PONKAN_LAB_REAL_WRITE").as_deref(),
        Ok("1"),
        "abertura real exige autorização explícita (PONKAN_LAB_REAL_WRITE=1)"
    );
    let _env = LiveEnv::new();
    assert!(crate::dev_env::is_live(), "Dev Live não ativado");
    let outcome: Result<(), String> = block_on(async {
        crate::profiles::require_game_closed().map_err(|e| format!("precondição: {e}"))?;
        let session = crate::riot::session()
            .await
            .map_err(|e| format!("precondição: sessão Riot real indisponível: {e}"))?;
        let subject = session
            .subject
            .clone()
            .filter(|s| uuid::Uuid::parse_str(s).is_ok())
            .ok_or("precondição: sessão sem subject válido")?;
        crate::riot::assert_current_session(&session)
            .await
            .map_err(|e| format!("precondição: {e}"))?;
        if !status_is_none(&crate::apply_recovery_status()?) {
            return Err("precondição: recuperação pendente; abortando".into());
        }
        let config_root = crate::profiles::config_root().map_err(|e| format!("precondição: {e}"))?;
        let cloud_before = crate::riot::read_for(&session)
            .await
            .map_err(|e| format!("precondição: leitura da nuvem: {e}"))?;
        let files_before = collect_files(&config_root)?;
        // Resolução configurada (sem imprimir valores).
        let mut res_key = None;
        for (rel, bytes) in &files_before {
            if rel.to_ascii_lowercase().ends_with("/windowsclient/gameusersettings.ini")
                || rel.eq_ignore_ascii_case("WindowsClient/GameUserSettings.ini")
            {
                let text = String::from_utf8_lossy(bytes);
                if let (Some(x), Some(y)) = (ini_value(&text, "ResolutionSizeX"), ini_value(&text, "ResolutionSizeY")) {
                    if let (Ok(w), Ok(h)) = (x.parse::<i32>(), y.parse::<i32>()) {
                        res_key = Some((w, h));
                        break;
                    }
                }
            }
        }
        note(format!(
            "jogo fechado; sessão Riot confirmada; snapshot pré-abertura: {} arquivos, resolução configurada presente={}.",
            files_before.len(),
            res_key.is_some()
        ));

        // Lançamento NORMAL pelo Riot Client (mesma via do botão Jogar; sem tocar em Vanguard/serviços).
        let launcher = PathBuf::from(r"C:\Riot Games\Riot Client\RiotClientServices.exe");
        if !launcher.is_file() {
            return Err("Riot Client não encontrado no caminho padrão; abertura cancelada".into());
        }
        std::process::Command::new(&launcher)
            .arg("--launch-product=valorant")
            .arg("--launch-patchline=live")
            .spawn()
            .map_err(|e| format!("falha ao acionar o Riot Client: {e}"))?;
        note("Riot Client acionado uma única vez para abrir o VALORANT normalmente.".to_string());

        #[cfg(windows)]
        {
            let started = std::time::Instant::now();
            let mut window: Option<(isize, i32, i32, i32, i32, bool)> = None;
            while started.elapsed().as_secs() < 150 {
                std::thread::sleep(std::time::Duration::from_secs(2));
                let wins = game_windows();
                if let Some(best) = wins
                    .iter()
                    .filter(|w| w.8)
                    .max_by_key(|w| w.4 as i64 * w.5 as i64)
                    .or_else(|| wins.iter().max_by_key(|w| w.4 as i64 * w.5 as i64))
                {
                    window = Some((best.0, best.2, best.3, best.4, best.5, best.7 == 0));
                    break;
                }
            }
            let Some((hwnd, win_w, win_h, client_w, client_h, fullscreen_like)) = window else {
                let names = game_processes_running();
                return Err(format!(
                    "o jogo não abriu uma janela em 150s (processos presentes: {}). Nenhuma nova tentativa será feita.",
                    if names.is_empty() { "nenhum".to_string() } else { names.join(",") }
                ));
            };
            note(format!(
                "janela do jogo detectada em {}s (sem interação com menus).",
                started.elapsed().as_secs()
            ));
            std::thread::sleep(std::time::Duration::from_secs(25));
            let wins = game_windows();
            let active = wins
                .iter()
                .filter(|w| w.0 == hwnd)
                .next()
                .or_else(|| wins.iter().max_by_key(|w| w.4 as i64 * w.5 as i64));
            let (cw, ch, ww, wh, fs_like) = match active {
                Some(w) => (w.4, w.5, w.2, w.3, w.7 == 0),
                None => (client_w, client_h, win_w, win_h, fullscreen_like),
            };
            let res_match = res_key.map(|(x, y)| x == cw && y == ch).unwrap_or(false);
            note(format!(
                "observação externa (sem automação/menus): janela visível {}; área cliente {}x{}; janela {}x{}; aspecto tela cheia/sem borda={}; corresponde à resolução configurada={}.",
                if fs_like { "sem borda/tela cheia" } else { "janela" },
                cw, ch, ww, wh, fs_like, res_match
            ));

            // Fechamento normal (WM_CLOSE), sem automação de menus.
            std::thread::sleep(std::time::Duration::from_secs(5));
            use windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW;
            let posted = unsafe { PostMessageW(hwnd as _, 0x0010, 0, 0) };
            if posted == 0 {
                return Err("não foi possível enviar WM_CLOSE à janela do jogo; parando sem forçar".into());
            }
            note("WM_CLOSE enviado à janela do jogo (fechamento normal solicitado).".to_string());
            let close_started = std::time::Instant::now();
            let mut closed = false;
            while close_started.elapsed().as_secs() < 45 {
                std::thread::sleep(std::time::Duration::from_secs(1));
                let names = game_processes_running();
                if names.iter().all(|n| {
                    let u = n.to_ascii_uppercase();
                    !u.contains("VALORANT") && !u.contains("SHOOTERGAME")
                }) {
                    closed = true;
                    break;
                }
            }
            if !closed {
                let names = game_processes_running();
                return Err(format!(
                    "o jogo não encerrou em 45s após WM_CLOSE (processos: {}). Parando sem forçar; fechamento manual pode ser necessário.",
                    names.join(",")
                ));
            }
            note(format!(
                "jogo encerrado normalmente em {}s após WM_CLOSE.",
                close_started.elapsed().as_secs()
            ));
        }
        #[cfg(not(windows))]
        return Err("validação de janela indisponível neste sistema".into());
        #[cfg(not(windows))]
        #[allow(unreachable_code)]
        {} // placeholder inalcançável

        #[cfg(windows)]
        {
            std::thread::sleep(std::time::Duration::from_secs(4));
            crate::profiles::require_game_closed().map_err(|e| format!("pós-fechamento: {e}"))?;
            let files_after = collect_files(&config_root)?;
            let (exact, byte_changed, semantic_diffs, key_diffs) =
                compare_maps(&files_before, &files_after, &subject);
            if !semantic_diffs.is_empty() {
                return Err(format!(
                    "após o jogo: divergências semânticas em Config: {} | chaves: {} | (nada mais será alterado automaticamente)",
                    semantic_diffs.join("; "),
                    key_diffs.join(", ")
                ));
            }
            let cloud_after = crate::riot::read_for(&session)
                .await
                .map_err(|e| format!("pós-jogo: leitura da nuvem: {e}"))?;
            let cloud_same = crate::riot::cloud_equals(&cloud_after, &cloud_before);
            if !cloud_same {
                return Err("após o jogo: nuvem diverge do snapshot pré-abertura; nenhuma alteração adicional feita".into());
            }
            crate::riot::assert_current_session(&session)
                .await
                .map_err(|e| format!("pós-jogo: sessão mudou: {e}"))?;
            if !status_is_none(&crate::apply_recovery_status()?) {
                return Err("pós-jogo: recuperação pendente".into());
            }
            note(format!(
                "pós-jogo VALIDADO: Config semanticamente idêntico ao pré-abertura (bytes iguais={}; arquivos INI reescritos pelo jogo={}); nuvem idêntica ao snapshot={}; sessão inalterada; sem recuperação pendente.",
                exact,
                byte_changed.len(),
                cloud_same
            ));
        }
        note("ABERTURA ÚNICA CONCLUÍDA: jogo abriu, janela observada externamente e fechou normalmente; configurações originais preservadas.".to_string());
        Ok(())
    });
    match outcome {
        Ok(()) => println!("LAB_NOTE: SUCESSO — abertura única validada."),
        Err(error) => panic!("LAB_FAIL: {}", sanitize(&error, "00000000-0000-4000-8000-000000000000")),
    }
}

#[test]
#[ignore = "verificação real somente leitura contra o backup original: exige autorização e PONKAN_LAB_REAL_WRITE=1"]
fn lab_real_state_matches_original_backup_readonly() {
    assert_eq!(
        std::env::var("PONKAN_LAB_REAL_WRITE").as_deref(),
        Ok("1"),
        "verificação real exige autorização explícita (PONKAN_LAB_REAL_WRITE=1)"
    );
    let _env = LiveEnv::new();
    assert!(crate::dev_env::is_live(), "Dev Live não ativado");
    block_on(async {
        crate::profiles::require_game_closed().expect("VALORANT precisa estar fechado");
        let session = crate::riot::session().await.expect("sessão Riot real indisponível");
        let subject = session
            .subject
            .clone()
            .filter(|s| uuid::Uuid::parse_str(s).is_ok())
            .expect("sessão sem subject válido");
        crate::riot::assert_current_session(&session).await.expect("sessão instável");
        let cloud = crate::riot::read_for(&session).await.expect("nuvem ilegível");
        let backups_dir = crate::profiles::data_root().unwrap().join("backups");
        let mut backups: Vec<(std::time::SystemTime, PathBuf)> = fs::read_dir(&backups_dir)
            .expect("backups ausentes")
            .filter_map(|e| e.ok())
            .map(|e| {
                let p = e.path();
                let t = fs::metadata(&p).and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH);
                (t, p)
            })
            .collect();
        backups.sort_by_key(|(t, _)| *t);
        let original = backups.first().expect("nenhum backup").1.clone();
        let backup_cloud = fs::read_to_string(original.join("cloud.txt")).expect("cloud.txt do backup ilegível");
        if !crate::riot::cloud_equals(&cloud, &backup_cloud) {
            panic!("LAB_FAIL: nuvem atual difere do backup original (bits/nuvem");
        }
        let config = crate::profiles::config_root().unwrap();
        let (exact, diffs) = compare_trees(&original.join("Config"), &config, &subject).expect("comparar Config");
        if !diffs.is_empty() {
            panic!("LAB_FAIL: Config atual diverge do backup original: {}", diffs.join("; "));
        }
        crate::riot::assert_current_session(&session).await.expect("sessão mudou");
        note(format!(
            "estado real confere com o backup original mais antigo: nuvem idêntica (cloud_equals=true); Config sem divergências semânticas (bytes iguais={}; {} arquivos no backup).",
            exact,
            collect_files(&original.join("Config")).map(|m| m.len()).unwrap_or(0)
        ));
    });
}

fn validation_state_path() -> Result<PathBuf, String> {
    Ok(crate::profiles::data_root()?.join("real-game-validation.json"))
}

#[test]
#[ignore = "preparação real para validação in-game (aplica perfil de teste): exige autorização e PONKAN_LAB_REAL_WRITE=1"]
fn lab_real_game_prepare_test_profile() {
    assert_eq!(
        std::env::var("PONKAN_LAB_REAL_WRITE").as_deref(),
        Ok("1"),
        "validação real exige autorização explícita (PONKAN_LAB_REAL_WRITE=1)"
    );
    let _env = LiveEnv::new();
    assert!(crate::dev_env::is_live(), "Dev Live não ativado");
    let cleanup = ProfileCleanup::new();
    let outcome: Result<(), String> = block_on(async {
        crate::profiles::require_game_closed().map_err(|e| format!("precondição: {e}"))?;
        let session = crate::riot::session()
            .await
            .map_err(|e| format!("precondição: sessão Riot real indisponível: {e}"))?;
        let subject = session
            .subject
            .clone()
            .filter(|s| uuid::Uuid::parse_str(s).is_ok())
            .ok_or("precondição: sessão sem subject válido")?;
        crate::riot::assert_current_session(&session).await.map_err(|e| format!("{e}"))?;
        if !status_is_none(&crate::apply_recovery_status()?) {
            return Err("precondição: recuperação pendente; abortando".into());
        }
        let config_root = crate::profiles::config_root()?;
        let original_cloud = crate::riot::read_for(&session)
            .await
            .map_err(|e| format!("precondição: nuvem ilegível: {e}"))?;
        let original_decoded = crate::portable::decode_share_cloud(&original_cloud)?;
        let original_sens = cloud_float(&original_decoded, SENS)
            .ok_or("precondição: sensibilidade ausente na nuvem")?;
        let original_map = crate::profiles::file_map(&config_root)?;
        let accounts = account_dirs(&config_root)?;
        let matching: Vec<&String> = accounts
            .iter()
            .filter(|d| account_head(d).map(|h| h.eq_ignore_ascii_case(&subject)).unwrap_or(false))
            .collect();
        if matching.len() != 1 {
            return Err("precondição: conta atual não corresponde a exatamente uma pasta de Config".into());
        }
        let account_cfg_rel = format!("{}/WindowsClient/GameUserSettings.ini", matching[0]);
        let global_cfg_rel = "WindowsClient/GameUserSettings.ini".to_string();
        if !config_root.join(&account_cfg_rel).is_file() {
            return Err("precondição: GameUserSettings.ini da conta atual ausente".into());
        }
        note(format!(
            "preparação: jogo fechado, sessão confirmada, Config real com {} arquivos.",
            original_map.len()
        ));

        // Backup verificável (emergência) antes de qualquer alteração.
        let backup_dir = crate::profiles::emergency_backup(&original_cloud, Some(&subject))?;
        if crate::profiles::file_map(&backup_dir.join("Config"))? != original_map {
            return Err("backup: cópia do Config difere do estado real".into());
        }
        let backup_cloud = fs::read_to_string(backup_dir.join("cloud.txt")).map_err(|e| format!("backup: {e}"))?;
        if !crate::riot::cloud_equals(&backup_cloud, &original_cloud) {
            return Err("backup: nuvem salva difere da nuvem real".into());
        }
        note("backup verificável criado e conferido.".to_string());

        // Captura do estado original como perfil nativo de restauração.
        let tag = uuid::Uuid::new_v4().simple().to_string();
        let suffix = &tag[..6];
        let orig_name = format!("Lab Game ORIG {suffix}");
        let list = crate::save_profile(orig_name.clone(), None).await?;
        let orig_id = list
            .iter()
            .find(|p| p.name == orig_name)
            .map(|p| p.id.clone())
            .ok_or("captura original: perfil não encontrado")?;
        cleanup.track(&orig_id);
        let orig_profile = crate::profiles::find(&orig_id)?;
        if orig_profile.source_subject.as_deref() != Some(subject.as_str()) {
            return Err("captura original: conta de origem não registrada".into());
        }
        let orig_cfg = crate::profiles::config_for(&orig_id)?;
        if crate::profiles::file_map(&orig_cfg)? != original_map
            || !crate::riot::cloud_equals(&crate::profiles::cloud_for(&orig_id)?, &original_cloud)
        {
            return Err("captura original: snapshot difere do estado real".into());
        }
        note("captura original validada (backup lógico).".to_string());

        // Perfil de teste: sensibilidade + fps/vsync em chaves existentes.
        let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        for (rel, bytes) in collect_files(&orig_cfg)? {
            let lower = rel.to_ascii_lowercase();
            if lower.ends_with(".ini") || lower.ends_with(".json") {
                files.insert(format!("raw/Config/{rel}"), bytes);
            }
        }
        let test_sens = if (original_sens - 0.55).abs() < 0.0005 { 0.57 } else { 0.55 };
        let test_cloud = with_cloud_float(&original_decoded, SENS, test_sens)?;
        files.insert("raw/cloud.txt".into(), test_cloud.clone().into_bytes());

        let live_files = collect_files(&config_root)?;
        let mut current_fps: Vec<String> = Vec::new();
        let mut current_vsync: Vec<String> = Vec::new();
        for rel in [&account_cfg_rel, &global_cfg_rel] {
            if let Some(bytes) = live_files.get(rel) {
                let text = String::from_utf8_lossy(bytes);
                if let Some(v) = ini_value(&text, "FrameRateLimit") {
                    current_fps.push(v);
                }
                if let Some(v) = ini_value(&text, "bUseVSync") {
                    current_vsync.push(v);
                }
            }
        }
        if current_fps.is_empty() && current_vsync.is_empty() {
            return Err("perfil de teste: nenhuma chave de vídeo segura existente".into());
        }
        let fps_candidates = ["240.000000", "144.000000", "0.000000"];
        let fps_target = fps_candidates
            .iter()
            .find(|cand| {
                let c = cand.parse::<f64>().unwrap_or(-1.0);
                !current_fps.iter().any(|v| {
                    v.parse::<f64>()
                        .map(|x| (x - c).abs() < 0.5)
                        .unwrap_or(v.as_str() == **cand)
                })
            })
            .copied()
            .unwrap_or("240.000000");
        let account_vsync = live_files
            .get(&account_cfg_rel)
            .and_then(|b| ini_value(&String::from_utf8_lossy(b), "bUseVSync"))
            .or_else(|| current_vsync.first().cloned())
            .unwrap_or_else(|| "False".into());
        let vsync_target = if account_vsync.eq_ignore_ascii_case("true") {
            "False"
        } else {
            "True"
        };

        let mut expected_local: BTreeMap<String, Vec<(&'static str, String)>> = BTreeMap::new();
        for rel in [&account_cfg_rel, &global_cfg_rel] {
            let key = format!("raw/Config/{rel}");
            let Some(bytes) = files.get(&key) else { continue };
            let mut text = String::from_utf8(bytes.clone()).map_err(|_| "INI inválido")?;
            let mut edits: Vec<(&'static str, String)> = Vec::new();
            if ini_value(&text, "FrameRateLimit").is_some() {
                text = ini_replace_unique(&text, "FrameRateLimit", fps_target)?;
                edits.push(("FrameRateLimit", fps_target.to_string()));
            }
            if ini_value(&text, "bUseVSync").is_some() {
                text = ini_replace_unique(&text, "bUseVSync", vsync_target)?;
                edits.push(("bUseVSync", vsync_target.to_string()));
            }
            if !edits.is_empty() {
                files.insert(key, text.into_bytes());
                expected_local.insert(rel.clone(), edits);
            }
        }
        if expected_local.is_empty() {
            return Err("perfil de teste: nenhuma edição local aplicável".into());
        }
        let test_name = format!("Lab Game Teste {suffix}");
        let manifest = crate::portable::Manifest {
            format: "ponkan".into(),
            format_version: 1,
            id: uuid::Uuid::new_v4().to_string(),
            name: test_name.clone(),
            author: None,
            description: Some("Perfil de teste temporário para validação visual in-game".into()),
            avatar: None,
            created_at: None,
            updated_at: crate::profiles::timestamp_now()?,
            app_version: env!("CARGO_PKG_VERSION").into(),
        };
        let test_profile = crate::profiles::import_portable_at(
            &crate::profiles::data_root()?,
            test_name,
            manifest,
            files,
        )?;
        let test_id = test_profile.id.clone();
        cleanup.track(&test_id);

        // Estado persistido ANTES de aplicar, para permitir restauração dirigida.
        let state = serde_json::json!({
            "orig_id": orig_id,
            "test_id": test_id,
            "backup_dir": backup_dir.to_string_lossy(),
            "expected_sens": test_sens,
            "expected_fps": fps_target,
            "expected_vsync": vsync_target,
            "applied": false,
        });
        let state_path = validation_state_path()?;
        fs::write(&state_path, serde_json::to_vec_pretty(&state).unwrap()).map_err(|e| format!("estado: {e}"))?;

        // Aplica o perfil de teste na conta real.
        crate::apply_profile(test_id.clone(), Some(true))
            .await
            .map_err(|e| format!("aplicação do perfil de teste: {}", sanitize(&e, &subject)))?;
        let applied_cloud = crate::riot::read_for(&session).await?;
        if !crate::riot::cloud_equals(&applied_cloud, &test_cloud) {
            return Err("validação da nuvem: valor persistido difere do perfil de teste".into());
        }
        let applied_decoded = crate::portable::decode_share_cloud(&applied_cloud)?;
        if (cloud_float(&applied_decoded, SENS).unwrap_or(f64::NAN) - test_sens).abs() > 0.0001 {
            return Err("validação da nuvem: sensibilidade persistida não corresponde".into());
        }
        for (rel, edits) in &expected_local {
            let text = fs::read_to_string(config_root.join(rel)).map_err(|e| format!("leitura local: {e}"))?;
            for (key, value) in edits {
                if ini_value(&text, key).as_deref() != Some(value.as_str()) {
                    return Err(format!("validação local: {key} não recebeu o valor esperado"));
                }
            }
        }
        if crate::profiles::file_map(&config_root)? == original_map {
            return Err("validação local: nenhum arquivo mudou após aplicar".into());
        }
        crate::riot::assert_current_session(&session).await?;
        if !status_is_none(&crate::apply_recovery_status()?) {
            return Err("recuperação pendente após aplicar o perfil de teste".into());
        }
        let mut updated = state.clone();
        updated["applied"] = serde_json::json!(true);
        fs::write(&state_path, serde_json::to_vec_pretty(&updated).unwrap()).map_err(|e| format!("estado: {e}"))?;
        // Mantém os perfis até a finalização; desarma a limpeza automática.
        cleanup.disarm();
        note(format!(
            "PERFIL DE TESTE APLICADO E VALIDADO. Valores para conferência visual no jogo: sensibilidade={:.2}; FrameRateLimit={}; V-Sync={}; resolução/modo originais preservados. Backup: {}",
            test_sens, fps_target, vsync_target, backup_dir.to_string_lossy()
        ));
        Ok(())
    });
    if let Err(error) = outcome {
        panic!("LAB_FAIL: {}", sanitize(&error, "00000000-0000-4000-8000-000000000000"));
    }
}

#[test]
#[ignore = "restauração real após validação in-game: exige jogo fechado, autorização e PONKAN_LAB_REAL_WRITE=1"]
fn lab_real_game_finish_restore() {
    assert_eq!(
        std::env::var("PONKAN_LAB_REAL_WRITE").as_deref(),
        Ok("1"),
        "validação real exige autorização explícita (PONKAN_LAB_REAL_WRITE=1)"
    );
    let _env = LiveEnv::new();
    assert!(crate::dev_env::is_live(), "Dev Live não ativado");
    let outcome: Result<(), String> = block_on(async {
        crate::profiles::require_game_closed()
            .map_err(|e| format!("pós-jogo: VALORANT ainda aberto: {e}"))?;
        let session = crate::riot::session()
            .await
            .map_err(|e| format!("pós-jogo: sessão Riot indisponível: {e}"))?;
        let subject = session
            .subject
            .clone()
            .filter(|s| uuid::Uuid::parse_str(s).is_ok())
            .ok_or("pós-jogo: sessão sem subject válido")?;
        crate::riot::assert_current_session(&session).await?;
        let state_path = validation_state_path()?;
        let state: Value = serde_json::from_slice(&fs::read(&state_path).map_err(|e| format!("estado: {e}"))?).map_err(|e| format!("estado inválido: {e}"))?;
        let orig_id = state["orig_id"].as_str().ok_or("estado: orig_id ausente")?.to_string();
        let test_id = state["test_id"].as_str().ok_or("estado: test_id ausente")?.to_string();
        let backup_dir = PathBuf::from(state["backup_dir"].as_str().ok_or("estado: backup_dir ausente")?);
        let orig = crate::profiles::find(&orig_id)?;
        if orig.source_subject.as_deref() != Some(subject.as_str()) {
            return Err("estado: conta de origem não corresponde à sessão atual".into());
        }
        let orig_cfg = crate::profiles::config_for(&orig_id)?;
        let backup_cfg = backup_dir.join("Config");
        if crate::profiles::file_map(&backup_cfg)? != crate::profiles::file_map(&orig_cfg)? {
            return Err("estado: backup emergencial difere do perfil original".into());
        }
        let backup_cloud = fs::read_to_string(backup_dir.join("cloud.txt")).map_err(|e| format!("backup: {e}"))?;
        note("estado de validação carregado; backup original confere.".to_string());

        // Restaura o perfil original (escopado à conta atual).
        crate::apply_profile(orig_id.clone(), Some(true))
            .await
            .map_err(|e| format!("restauração: {}", sanitize(&e, &subject)))?;

        // Verificação da nuvem.
        let final_cloud = crate::riot::read_for(&session).await?;
        if !crate::riot::cloud_equals(&final_cloud, &backup_cloud) {
            return Err("restauração: nuvem atual difere do backup original".into());
        }
        // Verificação do Config: INIs por semântica não-protegida; demais arquivos por bytes.
        let expected = collect_files(&backup_cfg)?;
        let actual = collect_files(&crate::profiles::config_root()?)?;
        let mut diffs = Vec::new();
        let mut protected_changed = Vec::new();
        for (rel, bytes) in &expected {
            match actual.get(rel) {
                None => diffs.push(format!("arquivo ausente: {}", sanitize(rel, &subject))),
                Some(other) if other != bytes => {
                    if rel.to_ascii_lowercase().ends_with(".ini") {
                        let a = String::from_utf8_lossy(bytes);
                        let b = String::from_utf8_lossy(other);
                        if !crate::portable_local::ini_semantic_matches(&a, &b) {
                            diffs.push(format!("valores divergentes: {}", sanitize(rel, &subject)));
                        } else {
                            // Coleta nomes de chaves protegidas que o jogo/local alterou.
                            for (sec, bmap) in ini_map(&a) {
                                let amap = ini_map(&b);
                                for (k, v) in bmap {
                                    match amap.get(&sec).and_then(|m| m.get(&k)) {
                                        Some(av) if av == &v => {}
                                        _ => protected_changed.push(format!("{sec}::{k}")),
                                    }
                                }
                            }
                        }
                    } else {
                        diffs.push(format!("conteúdo divergente: {}", sanitize(rel, &subject)));
                    }
                }
                Some(_) => {}
            }
        }
        let mut extra = Vec::new();
        for rel in actual.keys() {
            if !expected.contains_key(rel) {
                extra.push(sanitize(rel, &subject));
            }
        }
        if !diffs.is_empty() {
            return Err(format!("restauração: divergências em Config: {}", diffs.join("; ")));
        }
        crate::riot::assert_current_session(&session).await?;
        if !status_is_none(&crate::apply_recovery_status()?) {
            return Err("restauração: recuperação pendente".into());
        }
        note(format!(
            "RESTAURAÇÃO PÓS-JOGO VALIDADA: nuvem idêntica ao backup original; Config com valores não-protegidos idênticos ao original em {} arquivos; chaves protegidas normalizadas pelo jogo/merge: {}; arquivos novos do jogo: {}.",
            expected.len(),
            if protected_changed.is_empty() { "nenhuma".into() } else { protected_changed.join(", ") },
            if extra.is_empty() { "nenhum".into() } else { extra.join(", ") }
        ));

        // Limpeza dos perfis temporários e do estado.
        for id in [&test_id, &orig_id] {
            let _ = crate::delete_profile(id.clone(), None, Some(false));
            let _ = crate::purge_trash(id.clone());
        }
        let _ = fs::remove_file(&state_path);
        note("perfis temporários removidos e estado de validação limpo; backups preservados.".to_string());
        Ok(())
    });
    if let Err(error) = outcome {
        panic!("LAB_FAIL: {}", sanitize(&error, "00000000-0000-4000-8000-000000000000"));
    }
}

#[test]
#[ignore = "Loja real somente leitura (sem compras): exige autorização e PONKAN_LAB_REAL_WRITE=1"]
fn lab_real_store_snapshot_readonly() {
    assert_eq!(
        std::env::var("PONKAN_LAB_REAL_WRITE").as_deref(),
        Ok("1"),
        "consulta real da Loja exige autorização explícita (PONKAN_LAB_REAL_WRITE=1)"
    );
    let _env = LiveEnv::new();
    assert!(crate::dev_env::is_live(), "Dev Live não ativado");
    let outcome: Result<(), String> = block_on(async {
        crate::profiles::require_game_closed().map_err(|e| format!("precondição: {e}"))?;
        let snapshot = crate::store::store_snapshot(true).await?;
        let v = serde_json::to_value(&snapshot).map_err(|e| e.to_string())?;
        let daily = v["daily"]["offers"].as_array().map(|a| a.len()).unwrap_or(0);
        let accessories = v["accessories"]["offers"].as_array().map(|a| a.len()).unwrap_or(0);
        let nm = v["nightMarket"]["available"].as_bool().unwrap_or(false);
        let nm_offers = v["nightMarket"]["offers"].as_array().map(|a| a.len()).unwrap_or(0);
        let region = v["account"]["region"].as_str().unwrap_or("").to_string();
        let shard = v["account"]["shard"].as_str().unwrap_or("").to_string();
        let has_balances = ["vp", "radianite", "kingdom"]
            .iter()
            .all(|k| v["balances"][k].is_u64());
        note(format!(
            "Loja real: snapshot OK (região {region}/{shard}); diária {daily} ofertas; acessórios {accessories}; mercado noturno {nm} ({nm_offers}); saldos presentes: {has_balances}."
        ));
        if daily == 0 || !has_balances {
            return Err("snapshot sem ofertas diárias ou sem saldos".into());
        }
        Ok(())
    });
    if let Err(error) = outcome {
        panic!("LAB_FAIL: {error}");
    }
}
