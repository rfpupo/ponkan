//! Persistent, cross-process apply recovery. Never auto-write Riot or local data
//! without an explicit, user-initiated recovery action.
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
};
type R<T> = Result<T, String>;
pub(crate) type FileMap = BTreeMap<PathBuf, (u64, String)>;
const PENDING: &str = "apply-pending";
const BLOCKED: &str = "Existe uma aplicação interrompida. Os dados foram preservados; a recuperação precisa ser verificada.";

#[derive(Debug, PartialEq, Eq)]
enum State {
    Before,
    After,
    Ambiguous,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LocalState {
    Before,
    After,
}

const KEEP_CLOUD_MISMATCH: &str = "A nuvem não está coerente com as configurações que estão no jogo. Tente novamente ou restaure as configurações anteriores.";
const KEEP_LOCAL_UNVERIFIED: &str = "As configurações do jogo mudaram depois da interrupção e não puderam ser confirmadas com segurança.";
const KEEP_LOCAL_MISSING: &str = "As configurações atuais do jogo não foram encontradas.";

fn local_state(record: &Record, config: &Path) -> Option<LocalState> {
    let local = crate::profiles::file_map(config).ok()?;
    if local == record.before_local {
        Some(LocalState::Before)
    } else if local == record.after_local {
        Some(LocalState::After)
    } else {
        None
    }
}

/// Decisão necessária na nuvem para manter as configurações atuais do jogo.
///
/// "Manter configurações atuais" preserva exatamente o que está no jogo
/// (Config local) e a nuvem precisa ficar coerente com ele:
/// - local == before + nuvem == before: nada a fazer (Keep).
/// - local == before + nuvem == after: a nuvem recebeu o perfil novo, mas o
///   jogo continua com o antigo; desfaz somente a nuvem (Rollback via
///   `riot::rollback_for`, que só escreve se a nuvem atual for exatamente
///   `after`). Sem isso, a nuvem sobrescreveria as configurações mantidas.
/// - local == after + nuvem == after: nada a fazer (Keep).
/// - local == after + nuvem == before: recusado (fail-closed). Esse estado não
///   é produzido pelo fluxo normal (a nuvem é gravada antes do commit local);
///   empurrar `after_cloud` para a nuvem seria uma escrita não prevista nesta
///   ação, e "restore_before" continua sendo o caminho seguro para voltar às
///   configurações anteriores. Nenhum arquivo ou nuvem é alterado.
/// - local divergente/ausente ou nuvem desconhecida: recusado sem tocar nada.
#[derive(Debug, PartialEq, Eq)]
enum KeepCloudStep {
    Keep,
    Rollback,
}

fn keep_cloud_step(record: &Record, state: Option<LocalState>, cloud: &str) -> R<KeepCloudStep> {
    let before_cloud = crate::riot::cloud_equals(&record.before_cloud, cloud);
    let after_cloud = crate::riot::cloud_equals(&record.after_cloud, cloud);
    match state {
        Some(LocalState::Before) if before_cloud => Ok(KeepCloudStep::Keep),
        Some(LocalState::Before) if after_cloud => Ok(KeepCloudStep::Rollback),
        Some(LocalState::After) if after_cloud => Ok(KeepCloudStep::Keep),
        Some(_) => Err(KEEP_CLOUD_MISMATCH.into()),
        None => Err(KEEP_LOCAL_UNVERIFIED.into()),
    }
}

fn classify(record: &Record, cloud: &str, local: &FileMap) -> State {
    if crate::riot::cloud_equals(&record.before_cloud, cloud) && &record.before_local == local {
        State::Before
    } else if crate::riot::cloud_equals(&record.after_cloud, cloud) && &record.after_local == local
    {
        State::After
    } else {
        State::Ambiguous
    }
}

/// Verifica se o estado (nuvem + local) corresponde ao snapshot esperado.
/// Diferente de `classify`, não colapsa automaticamente em `Before` quando os
/// snapshots before/after são idênticos (caso legítimo de reaplicar o mesmo
/// perfil): cada ação compara com o snapshot que ela própria promete.
fn matches_expected(record: &Record, cloud: &str, local: &FileMap, expected: State) -> bool {
    match expected {
        State::Before => {
            crate::riot::cloud_equals(&record.before_cloud, cloud) && &record.before_local == local
        }
        State::After => {
            crate::riot::cloud_equals(&record.after_cloud, cloud) && &record.after_local == local
        }
        State::Ambiguous => false,
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    version: u8,
    subject: String,
    before_cloud: String,
    after_cloud: String,
    before_local: FileMap,
    after_local: FileMap,
    /// Nomes dos diretórios de stage/original (v3) para reconciliar uma
    /// interrupção entre os dois renames do commit (N02). Opcionais para
    /// compatibilidade com journals v2 legados.
    #[serde(default)]
    stage_dir: Option<String>,
    #[serde(default)]
    original_dir: Option<String>,
}

/// Estado de recuperação exposto à interface (sem dados privados).
#[derive(Serialize)]
#[serde(tag = "state")]
pub(crate) enum RecoveryStatus {
    #[serde(rename = "none")]
    None,
    #[serde(rename = "pending")]
    Pending {
        classification: String,
        subject: String,
        config_present: bool,
        backup_available: bool,
        can_restore_before: bool,
        can_complete_after: bool,
        can_keep_current: bool,
        can_quarantine: bool,
        blocked: Option<String>,
        detail: String,
    },
    #[serde(rename = "invalid")]
    Invalid {
        detail: String,
        can_quarantine: bool,
    },
}

fn io<T>(result: std::io::Result<T>) -> R<T> {
    result.map_err(|e| format!("Falha no registro de recuperação: {e}"))
}
fn pending_exists(root: &Path) -> R<bool> {
    crate::storage_lock::reject_reparse(root, true)?;
    let pending = root.join(PENDING);
    crate::storage_lock::reject_reparse(&pending, true)?;
    match fs::symlink_metadata(pending) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.to_string()),
    }
}

fn lock_root() -> R<PathBuf> {
    // Usa o mesmo diretório de locks de `storage_lock`: no Dev Sandbox fica
    // isolado em PonkanDevData\sandbox-data\locks; no Dev Live e na versão
    // publicada é `%LOCALAPPDATA%\PonkanLocks` (já que ambos operam a Config
    // real do VALORANT, compartilham locks e journals de recuperação para
    // serializar escritas concorrentes entre as duas instâncias).
    crate::storage_lock::locks_root()
}

/// Nome de diretório de reconciliação aceito: vazio (v2 legado) ou um único
/// componente relativo com o prefixo esperado, dentro da pasta pai de Config.
/// Impede que um journal corrompido/adulterado aponte para fora dela.
fn valid_recovery_dir_name(name: &Option<String>, prefix: &str) -> bool {
    let Some(name) = name else { return true };
    !name.contains(['/', '\\'])
        && name.starts_with(prefix)
        && Path::new(name).components().count() == 1
}

fn read_record(pending: &Path) -> R<Record> {
    let record_path = pending.join("record.json");
    crate::storage_lock::reject_reparse(&record_path, false)?;
    crate::storage_lock::reject_reparse(&pending.join("Config"), true)?;
    let record: Record =
        serde_json::from_slice(&io(fs::read(record_path))?).map_err(|_| BLOCKED.to_string())?;
    if !(record.version == 2 || record.version == 3)
        || uuid::Uuid::parse_str(&record.subject).is_err()
        || record.before_cloud.is_empty()
        || record.after_cloud.is_empty()
        || !valid_recovery_dir_name(&record.stage_dir, "Config-stage-")
        || !valid_recovery_dir_name(&record.original_dir, "Config-old-")
        || (record.version == 2
            && (record.stage_dir.is_some() || record.original_dir.is_some()))
    {
        return Err(BLOCKED.into());
    }
    Ok(record)
}

/// Backup durável do journal confere com o estado anterior registrado?
fn backup_available(record: &Record, pending: &Path) -> bool {
    crate::profiles::file_map(&pending.join("Config"))
        .map(|m| m == record.before_local)
        .unwrap_or(false)
}

fn begin_at(
    root: &Path,
    config: &Path,
    subject: &str,
    before_cloud: &str,
    after_cloud: &str,
    before: &FileMap,
    after: &FileMap,
    stage_dir: Option<&str>,
    original_dir: Option<&str>,
) -> R<()> {
    if pending_exists(root)? {
        return Err(BLOCKED.into());
    }
    uuid::Uuid::parse_str(subject).map_err(|_| "Identidade Riot inválida")?;
    if before_cloud.is_empty() || after_cloud.is_empty() {
        return Err(BLOCKED.into());
    }
    let stage = root.join(format!("apply-stage-{}", uuid::Uuid::new_v4()));
    io(fs::create_dir(&stage))?;
    // Guarda de limpeza: qualquer erro antes do rename para apply-pending
    // remove o stage para não deixar cópias do Config órfãs no lock root.
    struct StageGuard<'a> {
        path: &'a Path,
        keep: bool,
    }
    impl Drop for StageGuard<'_> {
        fn drop(&mut self) {
            if !self.keep {
                let _ = fs::remove_dir_all(self.path);
            }
        }
    }
    let mut stage_guard = StageGuard { path: &stage, keep: false };
    // No game write is permitted until the entire backup is durable and published.
    let backup = stage.join("Config");
    if let Err(error) = crate::profiles::copy_tree(config, &backup) {
        let _ = fs::remove_dir_all(&stage);
        return Err(error);
    }
    if crate::profiles::file_map(&backup).ok().as_ref() != Some(before)
        || crate::profiles::file_map(config).ok().as_ref() != Some(before)
    {
        let _ = fs::remove_dir_all(&stage);
        return Err("As configurações mudaram durante a preparação".into());
    }
    for entry in walkdir::WalkDir::new(&backup) {
        let entry = entry.map_err(|e| e.to_string())?;
        if entry.file_type().is_file() {
            io(fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(entry.path()))?
            .sync_all()
            .map_err(|e| e.to_string())?;
        }
    }
    let record = Record {
        version: 3,
        subject: subject.into(),
        before_cloud: before_cloud.into(),
        after_cloud: after_cloud.into(),
        before_local: before.clone(),
        after_local: after.clone(),
        stage_dir: stage_dir.map(str::to_owned),
        original_dir: original_dir.map(str::to_owned),
    };
    let bytes = serde_json::to_vec(&record).map_err(|e| e.to_string())?;
    let mut file = io(fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(stage.join("record.json")))?;
    io(file.write_all(&bytes))?;
    io(file.sync_all())?;
    drop(file);
    if pending_exists(root)? {
        return Err(BLOCKED.into());
    }
    io(fs::rename(&stage, root.join(PENDING)))?;
    stage_guard.keep = true;
    Ok(())
}

/// Localiza o diretório de uma reconciliação: usa o nome gravado no journal
/// quando presente; em journals v2 legados (sem caminho), faz varredura única
/// pelo prefixo comparando os hashes esperados. Ambíguo/ausente → None.
fn recovery_dir(recorded: &Option<String>, parent: &Path, prefix: &str, expected: &FileMap) -> Option<PathBuf> {
    if let Some(name) = recorded {
        let dir = parent.join(name);
        return (dir.is_dir() && crate::profiles::file_map(&dir).ok().as_ref() == Some(expected))
            .then_some(dir);
    }
    let mut found = None;
    let entries = fs::read_dir(parent).ok()?;
    for entry in entries.flatten() {
        if !entry.file_name().to_string_lossy().starts_with(prefix) {
            continue;
        }
        let path = entry.path();
        if !path.is_dir() || crate::profiles::file_map(&path).ok().as_ref() != Some(expected) {
            continue;
        }
        if found.is_some() {
            return None;
        }
        found = Some(path);
    }
    found
}

/// Restaura a pasta Config ausente a partir dos diretórios nomeados no journal
/// (N02), escolhendo o estado compatível com a nuvem atual antes de mover
/// qualquer arquivo. Só age quando o conteúdo é verificável contra os hashes
/// esperados; nuvem inesperada não altera o disco.
fn recover_missing_config(record: &Record, config: &Path, cloud: &str) -> R<()> {
    let parent = config.parent().ok_or(BLOCKED)?;
    let before = crate::riot::cloud_equals(&record.before_cloud, cloud);
    let after = crate::riot::cloud_equals(&record.after_cloud, cloud);
    if before {
        if let Some(dir) = recovery_dir(&record.original_dir, parent, "Config-old-", &record.before_local) {
            if fs::rename(&dir, config).is_ok() {
                return Ok(());
            }
        }
    }
    if after {
        if let Some(dir) = recovery_dir(&record.stage_dir, parent, "Config-stage-", &record.after_local) {
            if fs::rename(&dir, config).is_ok() {
                return Ok(());
            }
        }
    }
    Err(BLOCKED.into())
}

fn reconcile_at(root: &Path, config: &Path, subject: &str, cloud: &str, retain: bool) -> R<()> {
    if !pending_exists(root)? {
        return Ok(());
    }
    let pending = root.join(PENDING);
    let record = read_record(&pending)?;
    if record.subject != subject || !backup_available(&record, &pending) {
        return Err(BLOCKED.into());
    }
    // Config ausente: tenta recuperar pelos caminhos do journal antes de classificar.
    if !config.exists() {
        recover_missing_config(&record, config, cloud)?;
    }
    let local = crate::profiles::file_map(config).map_err(|_| BLOCKED)?;
    if classify(&record, cloud, &local) == State::Ambiguous {
        return Err(BLOCKED.into());
    }
    // Resolve atomically; retain interrupted-operation evidence, not routine duplicates.
    let resolved = root.join(format!("apply-resolved-{}", uuid::Uuid::new_v4()));
    io(fs::rename(&pending, &resolved))?;
    if !retain {
        let _ = fs::remove_dir_all(&resolved);
    }
    cleanup_orphans(&record, config);
    Ok(())
}

/// Remove diretórios de stage/original órfãos após uma resolução, somente quando
/// o conteúdo corresponde exatamente aos hashes registrados (nunca dados novos).
fn cleanup_orphans(record: &Record, config: &Path) {
    let Some(parent) = config.parent() else { return };
    for (name, expected) in [
        (&record.original_dir, &record.before_local),
        (&record.stage_dir, &record.after_local),
    ] {
        if let Some(name) = name {
            let dir = parent.join(name);
            if dir.is_dir() && crate::profiles::file_map(&dir).ok().as_ref() == Some(expected) {
                let _ = fs::remove_dir_all(&dir);
            }
        }
    }
}

pub(crate) fn begin(
    session: &crate::riot::Session,
    before_cloud: &str,
    after_cloud: &str,
    before: &FileMap,
    after: &FileMap,
    stage_dir: &str,
    original_dir: &str,
) -> R<()> {
    let subject = session
        .subject
        .as_deref()
        .ok_or("Identidade Riot indisponível")?;
    begin_at(
        &lock_root()?,
        &crate::profiles::config_root()?,
        subject,
        before_cloud,
        after_cloud,
        before,
        after,
        Some(stage_dir),
        Some(original_dir),
    )
}

pub(crate) async fn reconcile(session: &crate::riot::Session, retain: bool) -> R<()> {
    let root = lock_root()?;
    if !pending_exists(&root)? {
        return Ok(());
    }
    crate::profiles::require_game_closed()?;
    crate::riot::assert_current_session(session).await?;
    let cloud = crate::riot::read_for(session).await?;
    crate::riot::assert_current_session(session).await?;
    crate::profiles::require_game_closed()?;
    reconcile_at(
        &root,
        &crate::profiles::config_root()?,
        session.subject.as_deref().ok_or(BLOCKED)?,
        &cloud,
        retain,
    )
}

pub(crate) async fn reconcile_pending() -> R<()> {
    if pending_exists(&lock_root()?)? {
        reconcile(&crate::riot::session().await?, true).await?;
    }
    Ok(())
}

/// Status offline-safe para a interface: não consulta a Riot, apenas inspeciona
/// o journal e o estado local. A classificação fina (nuvem) ocorre na resolução.
pub(crate) fn status() -> R<RecoveryStatus> {
    let root = lock_root()?;
    if !pending_exists(&root)? {
        return Ok(RecoveryStatus::None);
    }
    let pending = root.join(PENDING);
    let config = crate::profiles::config_root()?;
    let config_present = config.exists();
    let record = match read_record(&pending) {
        Ok(r) => r,
        Err(_) => {
            let can_quarantine = quarantine_precondition(None, &config).is_ok();
            return Ok(RecoveryStatus::Invalid {
                detail: if can_quarantine {
                    "O registro da operação interrompida está ilegível. Os dados preservados podem ser colocados em quarentena com segurança.".into()
                } else {
                    "O registro da operação interrompida está ilegível e a pasta Config está ausente ou ilegível; recupere os dados antes de colocar em quarentena.".into()
                },
                can_quarantine,
            });
        }
    };
    let backup_available = backup_available(&record, &pending);
    if !backup_available {
        let can_quarantine = quarantine_precondition(Some(&record), &config).is_ok();
        return Ok(RecoveryStatus::Invalid {
            detail: if can_quarantine {
                "O backup da operação interrompida não pôde ser verificado. Coloque em quarentena para preservar os dados sem arriscar sobrescrever configurações.".into()
            } else {
                "O backup da operação interrompida não pôde ser verificado e a pasta Config está ausente ou diverge do registro; recupere os dados antes de colocar em quarentena.".into()
            },
            can_quarantine,
        });
    }
    let local = crate::profiles::file_map(&config).ok();
    let can_keep_current = matches!(
        &local,
        Some(m) if *m == record.before_local || *m == record.after_local
    );
    let can_quarantine = quarantine_precondition(Some(&record), &config).is_ok();
    let stage_recoverable = config.parent().is_some_and(|parent| {
        recovery_dir(
            &record.stage_dir,
            parent,
            "Config-stage-",
            &record.after_local,
        )
        .is_some()
    });
    let missing_recoverable =
        !config_present && (record.original_dir.is_some() || record.stage_dir.is_some());
    let (classification, detail) = match &local {
        Some(m) if *m == record.before_local => (
            "before",
            "As configurações anteriores estão intactas; o backup anterior pode ser restaurado.",
        ),
        Some(m) if *m == record.after_local => (
            "after",
            "As novas configurações já foram gravadas; a aplicação pode ser concluída com segurança.",
        ),
        None if missing_recoverable => (
            "before",
            "A pasta Config está ausente; o backup íntegro do registro permite restaurá-la ou concluir a operação se a nuvem já tiver sido gravada.",
        ),
        _ => (
            "ambiguous",
            "O estado não pôde ser determinado com segurança. Restaure o backup anterior ou coloque em quarentena; nada será apagado automaticamente.",
        ),
    };
    Ok(RecoveryStatus::Pending {
        classification: classification.into(),
        subject: record.subject.clone(),
        config_present,
        backup_available,
        // Restaurar o backup verificado é sempre seguro; concluir só após gravar.
        can_restore_before: backup_available,
        can_complete_after: classification == "after" || (!config_present && stage_recoverable),
        can_keep_current,
        can_quarantine,
        blocked: None,
        detail: detail.into(),
    })
}

/// Verificação ao vivo (jogo fechado, sessão atual e nuvem legível) usada por
/// "Tentar novamente": recalcula as ações realmente disponíveis sem alterar
/// arquivos, journal ou nuvem.
pub(crate) async fn retry() -> R<RecoveryStatus> {
    let root = lock_root()?;
    if !pending_exists(&root)? {
        return Ok(RecoveryStatus::None);
    }
    let base = status()?;
    if !matches!(&base, RecoveryStatus::Pending { .. }) {
        return Ok(base);
    }
    let RecoveryStatus::Pending {
        classification,
        subject,
        config_present,
        backup_available,
        can_quarantine,
        detail,
        ..
    } = base
    else {
        unreachable!()
    };
    let pending = root.join(PENDING);
    let record = read_record(&pending)?;
    let config = crate::profiles::config_root()?;
    let build = |can_restore_before: bool,
                 can_keep_current: bool,
                 can_complete_after: bool,
                 blocked: Option<&str>| RecoveryStatus::Pending {
        classification: classification.clone(),
        subject: subject.clone(),
        config_present,
        backup_available,
        can_restore_before,
        can_complete_after,
        can_keep_current,
        can_quarantine,
        blocked: blocked.map(str::to_owned),
        detail: detail.clone(),
    };
    if crate::profiles::require_game_closed().is_err() {
        return Ok(build(false, false, false, Some("game_open")));
    }
    let session = match crate::riot::session().await {
        Ok(session) => session,
        Err(_) => return Ok(build(false, false, false, Some("riot_unavailable"))),
    };
    if record.subject != session.subject.clone().unwrap_or_default() {
        return Ok(build(false, false, false, Some("account_mismatch")));
    }
    let cloud = match crate::riot::read_for(&session).await {
        Ok(cloud) => cloud,
        Err(_) => return Ok(build(false, false, false, Some("cloud_unavailable"))),
    };
    if crate::riot::assert_current_session(&session).await.is_err() {
        return Ok(build(false, false, false, Some("account_mismatch")));
    }
    let (can_restore_before, can_keep_current, can_complete_after, blocked) =
        live_availability(&record, &config, &pending, &cloud);
    Ok(build(
        can_restore_before,
        can_keep_current,
        can_complete_after,
        blocked,
    ))
}

fn live_availability(
    record: &Record,
    config: &Path,
    pending: &Path,
    cloud: &str,
) -> (bool, bool, bool, Option<&'static str>) {
    let backup_available = backup_available(record, pending);
    let local = local_state(record, config);
    let cloud_before = crate::riot::cloud_equals(&record.before_cloud, cloud);
    let cloud_after = crate::riot::cloud_equals(&record.after_cloud, cloud);
    let stage_recoverable = config.parent().is_some_and(|parent| {
        recovery_dir(
            &record.stage_dir,
            parent,
            "Config-stage-",
            &record.after_local,
        )
        .is_some()
    });
    let can_restore_before = backup_available && (cloud_before || cloud_after);
    let can_keep_current = match local {
        Some(LocalState::Before) => cloud_before || cloud_after,
        Some(LocalState::After) => cloud_after,
        None => false,
    };
    // complete_after (ensure_local_after) aceita: Config já em after, OU stage
    // íntegro quando o Config está em before ou ausente (instalação verificada
    // preserva o que existir). Espelhar exatamente isso evita recusar na UI uma
    // conclusão que resolve_at executa com segurança.
    let can_complete_local = match local {
        Some(LocalState::After) => true,
        Some(LocalState::Before) => stage_recoverable,
        None => !config.exists() && stage_recoverable,
    };
    let can_complete_after = cloud_after && can_complete_local;
    let blocked = if can_restore_before || can_keep_current || can_complete_after {
        None
    } else if local.is_none()
        && (config.exists()
            || (record.original_dir.is_none() && record.stage_dir.is_none()))
    {
        Some("state_unverifiable")
    } else {
        Some("cloud_mismatch")
    };
    (can_restore_before, can_keep_current, can_complete_after, blocked)
}

/// Instala `source` (verificado contra `expected`) como `config`. O estado atual
/// divergente é preservado em `Config-preserved-<uuid>`; a troca só acontece
/// depois de a cópia preparada ser verificada. Interrupções no meio deixam
/// `config` ausente ou intacta e o estado preservado continua no disco.
fn install_verified(source: &Path, expected: &FileMap, config: &Path) -> R<()> {
    let parent = config.parent().ok_or(BLOCKED)?;
    let staging = parent.join(format!("Config-recovery-{}", uuid::Uuid::new_v4()));
    if let Err(error) = crate::profiles::copy_tree(source, &staging) {
        let _ = fs::remove_dir_all(&staging);
        return Err(error);
    }
    if crate::profiles::file_map(&staging).ok().as_ref() != Some(expected) {
        let _ = fs::remove_dir_all(&staging);
        return Err("Falha ao preparar a recuperação das configurações".into());
    }
    let displaced = if config.exists() {
        let preserved = parent.join(format!("Config-preserved-{}", uuid::Uuid::new_v4()));
        if let Err(e) = fs::rename(config, &preserved) {
            let _ = fs::remove_dir_all(&staging);
            return Err(format!("Falha ao preservar o estado atual: {e}"));
        }
        Some(preserved)
    } else {
        None
    };
    if let Err(e) = fs::rename(&staging, config) {
        if let Some(preserved) = &displaced {
            let _ = fs::rename(preserved, config);
        }
        let _ = fs::remove_dir_all(&staging);
        return Err(format!("Falha ao restaurar as configurações: {e}"));
    }
    if crate::profiles::file_map(config).ok().as_ref() != Some(expected) {
        let _ = fs::remove_dir_all(config);
        if let Some(preserved) = &displaced {
            let _ = fs::rename(preserved, config);
        }
        return Err("Falha ao verificar as configurações recuperadas".into());
    }
    Ok(())
}

fn ensure_local_before(record: &Record, config: &Path, root: &Path) -> R<()> {
    if crate::profiles::file_map(config).ok().as_ref() == Some(&record.before_local) {
        return Ok(());
    }
    // Restaura a partir do backup durável do journal (estado anterior).
    let pending_backup = root.join(PENDING).join("Config");
    if crate::profiles::file_map(&pending_backup).ok().as_ref() != Some(&record.before_local) {
        return Err(BLOCKED.into());
    }
    install_verified(&pending_backup, &record.before_local, config)
}

fn ensure_local_after(record: &Record, config: &Path) -> R<()> {
    let local = match crate::profiles::file_map(config) {
        Ok(map) => Some(map),
        Err(_) if !config.exists() => None,
        Err(_) => {
            return Err(
                "O estado local não pôde ser lido com segurança; conclusão indisponível".into(),
            )
        }
    };
    if local.as_ref() == Some(&record.after_local) {
        return Ok(());
    }
    if local.is_some() && local.as_ref() != Some(&record.before_local) {
        return Err("O estado local divergiu do registro; conclusão indisponível".into());
    }
    let parent = config.parent().ok_or(BLOCKED)?;
    let Some(stage) = recovery_dir(
        &record.stage_dir,
        parent,
        "Config-stage-",
        &record.after_local,
    ) else {
        return Err("O estado local não corresponde ao perfil aplicado; conclusão indisponível".into());
    };
    // Completa a troca preservando qualquer Config ainda presente.
    install_verified(&stage, &record.after_local, config)
}

/// Quarentena só libera operações quando o estado local está íntegro o
/// bastante para não depender do journal (Config presente e, quando o registro
/// é legível, consistente com o estado anterior ou posterior registrado).
fn quarantine_precondition(record: Option<&Record>, config: &Path) -> R<()> {
    let local = crate::profiles::file_map(config).map_err(|_| {
        "A pasta Config está ausente ou ilegível; recupere os dados antes de colocar o registro em quarentena.".to_string()
    })?;
    if let Some(record) = record {
        if local != record.before_local && local != record.after_local {
            return Err(
                "O estado local diverge do registro da operação interrompida; restaure ou conclua a recuperação antes de colocar em quarentena.".into(),
            );
        }
    }
    Ok(())
}

fn resolve_at(root: &Path, config: &Path, subject: &str, cloud: &str, action: &str) -> R<()> {
    if !pending_exists(root)? {
        return Ok(());
    }
    let pending = root.join(PENDING);
    if action == "quarantine" {
        quarantine_precondition(read_record(&pending).ok().as_ref(), config)?;
        // Preserva integralmente a evidência; nunca apaga dados.
        let quarantined = root.join(format!("apply-quarantined-{}", uuid::Uuid::new_v4()));
        io(fs::rename(&pending, &quarantined))?;
        return Ok(());
    }
    let record = read_record(&pending)?;
    if record.subject != subject || !backup_available(&record, &pending) {
        return Err(BLOCKED.into());
    }
    // Valida a nuvem ANTES de substituir arquivos locais.
    let expected = match action {
        "restore_before" => {
            if !crate::riot::cloud_equals(&record.before_cloud, cloud) {
                return Err(
                    "A nuvem não está no estado esperado para esta recuperação. Reaplique o perfil desejado ou coloque em quarentena.".into(),
                );
            }
            ensure_local_before(&record, config, root)?;
            State::Before
        }
        "complete_after" => {
            if !crate::riot::cloud_equals(&record.after_cloud, cloud) {
                return Err(
                    "A nuvem não está no estado esperado para esta recuperação. Reaplique o perfil desejado ou coloque em quarentena.".into(),
                );
            }
            ensure_local_after(&record, config)?;
            State::After
        }
        "keep_current" => {
            let local = crate::profiles::file_map(config).map_err(|_| KEEP_LOCAL_MISSING.to_string())?;
            let state = if local == record.before_local {
                Some(LocalState::Before)
            } else if local == record.after_local {
                Some(LocalState::After)
            } else {
                None
            };
            match keep_cloud_step(&record, state, cloud)? {
                KeepCloudStep::Keep => {}
                // Só `resolve` executa o rollback da nuvem (com sessão/lock e
                // rollback_for verificado); aqui a nuvem já deve estar de acordo.
                KeepCloudStep::Rollback => return Err(KEEP_CLOUD_MISMATCH.into()),
            }
            match state {
                Some(LocalState::Before) => State::Before,
                Some(LocalState::After) => State::After,
                None => return Err(KEEP_LOCAL_UNVERIFIED.into()),
            }
        }
        _ => return Err("Ação de recuperação desconhecida".into()),
    };
    let local = crate::profiles::file_map(config).map_err(|_| BLOCKED)?;
    if !matches_expected(&record, cloud, &local, expected) {
        return Err(
            "A nuvem não está no estado esperado para esta recuperação. Reaplique o perfil desejado ou coloque em quarentena.".into(),
        );
    }
    let resolved = root.join(format!("apply-resolved-{}", uuid::Uuid::new_v4()));
    io(fs::rename(&pending, &resolved))?;
    cleanup_orphans(&record, config);
    Ok(())
}

/// Resolução assistida iniciada pelo usuário. Exige jogo fechado e sessão atual.
pub(crate) async fn resolve(action: &str) -> R<()> {
    let root = lock_root()?;
    if !pending_exists(&root)? {
        return Ok(());
    }
    crate::profiles::require_game_closed()?;
    let config = crate::profiles::config_root()?;
    if action == "quarantine" {
        // A quarentena só move a evidência preservada e não altera Config,
        // nuvem ou conta: não deve depender de sessão Riot disponível.
        return resolve_at(&root, &config, "", "", action);
    }
    let session = crate::riot::session().await?;
    crate::riot::assert_current_session(&session).await?;
    let subject = session.subject.as_deref().ok_or(BLOCKED)?;
    let pending = root.join(PENDING);
    let record = read_record(&pending)?;
    if record.subject != subject || !backup_available(&record, &pending) {
        return Err(BLOCKED.into());
    }
    let cloud = match action {
        "restore_before" => {
            // Contrato §1.2: rollback da nuvem (after → before) antes de restaurar o
            // local; rollback_for recusa mudanças inesperadas sem tocar nada.
            crate::riot::rollback_for(&session, &record.before_cloud, &record.after_cloud).await?;
            crate::profiles::require_game_closed()?;
            crate::riot::assert_current_session(&session).await?;
            // Relê a nuvem real após o rollback em vez de confiar no literal.
            crate::riot::read_for(&session).await?
        }
        "keep_current" => {
            let cloud = crate::riot::read_for(&session).await?;
            crate::riot::assert_current_session(&session).await?;
            crate::profiles::require_game_closed()?;
            let state = local_state(&record, &config);
            match keep_cloud_step(&record, state, &cloud)? {
                KeepCloudStep::Keep => cloud,
                KeepCloudStep::Rollback => {
                    // A nuvem já recebeu o perfil, mas as configurações atuais no jogo
                    // são as anteriores: desfaz apenas a nuvem para mantê-las.
                    crate::riot::rollback_for(&session, &record.before_cloud, &record.after_cloud)
                        .await?;
                    crate::profiles::require_game_closed()?;
                    crate::riot::assert_current_session(&session).await?;
                    if local_state(&record, &config) != Some(LocalState::Before) {
                        return Err(KEEP_LOCAL_UNVERIFIED.into());
                    }
                    crate::riot::assert_current_session(&session).await?;
                    crate::riot::read_for(&session).await?
                }
            }
        }
        _ => {
            let cloud = crate::riot::read_for(&session).await?;
            crate::riot::assert_current_session(&session).await?;
            crate::profiles::require_game_closed()?;
            cloud
        }
    };
    // Última checagem antes de tocar arquivos locais/renomear o journal.
    crate::profiles::require_game_closed()?;
    crate::riot::assert_current_session(&session).await?;
    resolve_at(&root, &config, subject, &cloud, action)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TempDir;
    use uuid::Uuid;

    fn config_with_file(dir: &Path) {
        let ini = dir.join("WindowsClient").join("GameUserSettings.ini");
        fs::create_dir_all(ini.parent().unwrap()).unwrap();
        fs::write(ini, b"ResolutionSizeX=1920\n").unwrap();
    }

    #[test]
    fn begin_creates_pending_and_reconcile_resolves() {
        let root = TempDir::new("rec");
        let config = TempDir::new("cfg");
        config_with_file(config.path());
        let subject = Uuid::new_v4().to_string();
        let before = crate::profiles::file_map(config.path()).unwrap();
        let after = before.clone();
        begin_at(
            root.path(),
            config.path(),
            &subject,
            "B",
            "A",
            &before,
            &after,
            None,
            None,
        )
        .unwrap();
        let pending = root.path().join(PENDING);
        assert!(pending.join("record.json").exists());
        assert!(pending
            .join("Config")
            .join("WindowsClient")
            .join("GameUserSettings.ini")
            .exists());
        reconcile_at(root.path(), config.path(), &subject, "B", false).unwrap();
        assert!(!pending.exists());
    }

    #[test]
    fn begin_rejects_invalid_subject() {
        let root = TempDir::new("rec");
        let config = TempDir::new("cfg");
        config_with_file(config.path());
        let before = crate::profiles::file_map(config.path()).unwrap();
        let error = begin_at(
            root.path(),
            config.path(),
            "not-a-uuid",
            "B",
            "A",
            &before,
            &before,
            None,
            None,
        )
        .unwrap_err();
        assert!(error.contains("Identidade Riot inválida"), "{error}");
    }

    #[test]
    fn begin_rejects_empty_cloud() {
        let root = TempDir::new("rec");
        let config = TempDir::new("cfg");
        config_with_file(config.path());
        let subject = Uuid::new_v4().to_string();
        let before = crate::profiles::file_map(config.path()).unwrap();
        assert!(begin_at(
            root.path(),
            config.path(),
            &subject,
            "",
            "A",
            &before,
            &before,
            None,
            None
        )
        .is_err());
    }

    #[test]
    fn second_begin_is_blocked_while_pending() {
        let root = TempDir::new("rec");
        let config = TempDir::new("cfg");
        config_with_file(config.path());
        let subject = Uuid::new_v4().to_string();
        let before = crate::profiles::file_map(config.path()).unwrap();
        begin_at(
            root.path(),
            config.path(),
            &subject,
            "B",
            "A",
            &before,
            &before,
            None,
            None,
        )
        .unwrap();
        let error = begin_at(
            root.path(),
            config.path(),
            &subject,
            "B",
            "A",
            &before,
            &before,
            None,
            None,
        )
        .unwrap_err();
        assert!(error.contains("aplicação interrompida"), "{error}");
    }

    #[test]
    fn ambiguous_local_state_blocks_recovery() {
        let root = TempDir::new("rec");
        let config = TempDir::new("cfg");
        config_with_file(config.path());
        let subject = Uuid::new_v4().to_string();
        let before = crate::profiles::file_map(config.path()).unwrap();
        begin_at(
            root.path(),
            config.path(),
            &subject,
            "B",
            "A",
            &before,
            &before,
            None,
            None,
        )
        .unwrap();
        fs::write(config.path().join("extra.ini"), b"x").unwrap();
        let error = reconcile_at(root.path(), config.path(), &subject, "B", false).unwrap_err();
        assert!(error.contains("aplicação interrompida"), "{error}");
        assert!(root.path().join(PENDING).exists());
    }

    #[test]
    fn classify_distinguishes_before_after_ambiguous() {
        let mut before = FileMap::new();
        before.insert(PathBuf::from("a.ini"), (3, "h1".into()));
        let mut after = FileMap::new();
        after.insert(PathBuf::from("a.ini"), (3, "h2".into()));
        let record = Record {
            version: 3,
            subject: "x".into(),
            before_cloud: "B".into(),
            after_cloud: "A".into(),
            before_local: before.clone(),
            after_local: after.clone(),
            stage_dir: None,
            original_dir: None,
        };
        assert_eq!(classify(&record, "B", &before), State::Before);
        assert_eq!(classify(&record, "A", &after), State::After);
        assert_eq!(classify(&record, "X", &before), State::Ambiguous);
    }

    #[test]
    fn missing_config_recovered_from_named_original() {
        let root = TempDir::new("rec");
        let parent = TempDir::new("parent");
        let config = parent.path().join("Config");
        config_with_file(&config);
        let subject = Uuid::new_v4().to_string();
        let before = crate::profiles::file_map(&config).unwrap();
        // Simula commit interrompido: Config virou Config-old-{id}.
        let original_name = format!("Config-old-{}", Uuid::new_v4());
        fs::rename(&config, parent.path().join(&original_name)).unwrap();
        begin_at(
            root.path(),
            &parent.path().join(&original_name),
            &subject,
            "B",
            "A",
            &before,
            &before,
            None,
            Some(&original_name),
        )
        .unwrap();
        assert!(!config.exists());
        // Reconcile com nuvem "before" deve restaurar Config a partir do original.
        reconcile_at(root.path(), &config, &subject, "B", false).unwrap();
        assert!(config.exists());
        assert_eq!(crate::profiles::file_map(&config).unwrap(), before);
        assert!(!parent.path().join(&original_name).exists());
    }

    #[test]
    fn quarantine_preserves_evidence_and_unblocks() {
        let root = TempDir::new("rec");
        let config = TempDir::new("cfg");
        config_with_file(config.path());
        let subject = Uuid::new_v4().to_string();
        let before = crate::profiles::file_map(config.path()).unwrap();
        begin_at(
            root.path(),
            config.path(),
            &subject,
            "B",
            "A",
            &before,
            &before,
            None,
            None,
        )
        .unwrap();
        resolve_at(root.path(), config.path(), &subject, "X", "quarantine").unwrap();
        assert!(!root.path().join(PENDING).exists());
        let quarantined: Vec<_> = fs::read_dir(root.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().starts_with("apply-quarantined-"))
            .collect();
        assert_eq!(quarantined.len(), 1);
        assert!(quarantined[0].path().join("record.json").exists());
    }

    #[test]
    fn restore_before_recovers_local_and_resolves() {
        let root = TempDir::new("rec");
        let parent = TempDir::new("rec-parent");
        let config = parent.path().join("Config");
        config_with_file(&config);
        let subject = Uuid::new_v4().to_string();
        let before = crate::profiles::file_map(&config).unwrap();
        begin_at(
            root.path(),
            &config,
            &subject,
            "B",
            "A",
            &before,
            &before,
            None,
            None,
        )
        .unwrap();
        // Estado local divergiu; restaurar antes deve recuperar do backup.
        fs::write(config.join("WindowsClient/GameUserSettings.ini"), b"changed").unwrap();
        resolve_at(root.path(), &config, &subject, "B", "restore_before").unwrap();
        assert_eq!(crate::profiles::file_map(&config).unwrap(), before);
        assert!(!root.path().join(PENDING).exists());
        // O estado divergente foi preservado, não apagado.
        let preserved: Vec<_> = fs::read_dir(parent.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().starts_with("Config-preserved-"))
            .collect();
        assert_eq!(preserved.len(), 1);
        assert_eq!(
            fs::read(preserved[0].path().join("WindowsClient/GameUserSettings.ini")).unwrap(),
            b"changed"
        );
    }

    #[test]
    fn restore_before_validates_cloud_before_touching_local() {
        let root = TempDir::new("rec");
        let parent = TempDir::new("rec-parent");
        let config = parent.path().join("Config");
        config_with_file(&config);
        let subject = Uuid::new_v4().to_string();
        let before = crate::profiles::file_map(&config).unwrap();
        begin_at(
            root.path(),
            &config,
            &subject,
            "B",
            "A",
            &before,
            &before,
            None,
            None,
        )
        .unwrap();
        fs::write(config.join("WindowsClient/GameUserSettings.ini"), b"divergent").unwrap();
        let divergent = crate::profiles::file_map(&config).unwrap();
        // Nuvem inesperada: deve recusar sem mexer no Config nem criar preservados.
        assert!(resolve_at(root.path(), &config, &subject, "X", "restore_before").is_err());
        assert_eq!(crate::profiles::file_map(&config).unwrap(), divergent);
        assert!(root.path().join(PENDING).exists());
        assert!(!fs::read_dir(parent.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .any(|e| e.file_name().to_string_lossy().starts_with("Config-preserved-")));
    }

    #[test]
    fn complete_after_restores_missing_config_from_stage() {
        let root = TempDir::new("rec");
        let parent = TempDir::new("parent");
        let config = parent.path().join("Config");
        config_with_file(&config);
        let subject = Uuid::new_v4().to_string();
        let before = crate::profiles::file_map(&config).unwrap();
        // Stage com o estado posterior; original renomeado (crash entre renames).
        let stage_name = format!("Config-stage-{}", Uuid::new_v4());
        let original_name = format!("Config-old-{}", Uuid::new_v4());
        let stage = parent.path().join(&stage_name);
        fs::create_dir_all(stage.join("WindowsClient")).unwrap();
        fs::write(
            stage.join("WindowsClient/GameUserSettings.ini"),
            b"ResolutionSizeX=2560\n",
        )
        .unwrap();
        let after = crate::profiles::file_map(&stage).unwrap();
        begin_at(
            root.path(),
            &config,
            &subject,
            "B",
            "A",
            &before,
            &after,
            Some(&stage_name),
            Some(&original_name),
        )
        .unwrap();
        fs::rename(&config, parent.path().join(&original_name)).unwrap();
        assert!(!config.exists());
        // Nuvem ainda no estado anterior: concluir não pode agir.
        assert!(resolve_at(root.path(), &config, &subject, "B", "complete_after").is_err());
        assert!(!config.exists());
        assert!(root.path().join(PENDING).exists());
        resolve_at(root.path(), &config, &subject, "A", "complete_after").unwrap();
        assert_eq!(crate::profiles::file_map(&config).unwrap(), after);
        assert!(!root.path().join(PENDING).exists());
    }

    #[test]
    fn complete_after_verifies_cloud_before_replacing_divergent_local() {
        let root = TempDir::new("rec");
        let parent = TempDir::new("parent");
        let config = parent.path().join("Config");
        config_with_file(&config);
        let subject = Uuid::new_v4().to_string();
        let before = crate::profiles::file_map(&config).unwrap();
        let stage_name = format!("Config-stage-{}", Uuid::new_v4());
        let stage = parent.path().join(&stage_name);
        fs::create_dir_all(stage.join("WindowsClient")).unwrap();
        fs::write(
            stage.join("WindowsClient/GameUserSettings.ini"),
            b"ResolutionSizeX=2560\n",
        )
        .unwrap();
        let after = crate::profiles::file_map(&stage).unwrap();
        begin_at(
            root.path(),
            &config,
            &subject,
            "B",
            "A",
            &before,
            &after,
            Some(&stage_name),
            None,
        )
        .unwrap();
        // Config presente no estado anterior: conclusão pode trocar usando o stage.
        resolve_at(root.path(), &config, &subject, "A", "complete_after").unwrap();
        assert_eq!(crate::profiles::file_map(&config).unwrap(), after);
        assert!(parent
            .path()
            .read_dir()
            .unwrap()
            .filter_map(|e| e.ok())
            .any(|e| e.file_name().to_string_lossy().starts_with("Config-preserved-")));
    }

    #[test]
    fn quarantine_rejected_when_local_missing_or_divergent() {
        let root = TempDir::new("rec");
        let parent = TempDir::new("parent");
        let config = parent.path().join("Config");
        config_with_file(&config);
        let subject = Uuid::new_v4().to_string();
        let before = crate::profiles::file_map(&config).unwrap();
        begin_at(
            root.path(),
            &config,
            &subject,
            "B",
            "A",
            &before,
            &before,
            None,
            None,
        )
        .unwrap();
        // Estado divergente: quarentena não pode liberar operações.
        fs::write(config.join("WindowsClient/GameUserSettings.ini"), b"divergent").unwrap();
        assert!(resolve_at(root.path(), &config, &subject, "X", "quarantine").is_err());
        assert!(root.path().join(PENDING).exists());
        // Config ausente: idem.
        fs::remove_dir_all(&config).unwrap();
        assert!(resolve_at(root.path(), &config, &subject, "X", "quarantine").is_err());
        assert!(root.path().join(PENDING).exists());
        // Restaurado o estado consistente, a quarentena é permitida.
        fs::create_dir_all(config.join("WindowsClient")).unwrap();
        fs::write(
            config.join("WindowsClient/GameUserSettings.ini"),
            b"ResolutionSizeX=1920\n",
        )
        .unwrap();
        assert_eq!(crate::profiles::file_map(&config).unwrap(), before);
        resolve_at(root.path(), &config, &subject, "X", "quarantine").unwrap();
        assert!(!root.path().join(PENDING).exists());
    }

    fn pending_fixture(
        root: &TempDir,
        parent: &TempDir,
        before_sensitivity: &str,
        after_sensitivity: &str,
    ) -> (PathBuf, String, FileMap, FileMap) {
        let config = parent.path().join("Config");
        let ini = config.join("WindowsClient/GameUserSettings.ini");
        fs::create_dir_all(ini.parent().unwrap()).unwrap();
        fs::write(&ini, format!("MouseSensitivity={before_sensitivity}\n")).unwrap();
        let before = crate::profiles::file_map(&config).unwrap();
        let stage = parent.path().join(format!("Config-stage-{}", Uuid::new_v4()));
        fs::create_dir_all(stage.join("WindowsClient")).unwrap();
        fs::write(
            stage.join("WindowsClient/GameUserSettings.ini"),
            format!("MouseSensitivity={after_sensitivity}\n"),
        )
        .unwrap();
        let after = crate::profiles::file_map(&stage).unwrap();
        let subject = Uuid::new_v4().to_string();
        begin_at(
            root.path(),
            &config,
            &subject,
            "B",
            "A",
            &before,
            &after,
            None,
            None,
        )
        .unwrap();
        (config, subject, before, after)
    }

    #[test]
    fn keep_current_preserves_local_before_and_resolves() {
        let root = TempDir::new("rec");
        let parent = TempDir::new("keep-parent");
        let (config, subject, before, _) = pending_fixture(&root, &parent, "0.5", "0.7");
        resolve_at(root.path(), &config, &subject, "B", "keep_current").unwrap();
        assert_eq!(crate::profiles::file_map(&config).unwrap(), before);
        assert!(!root.path().join(PENDING).exists());
        // Evidência preservada, não apagada.
        assert!(fs::read_dir(root.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .any(|e| e
                .file_name()
                .to_string_lossy()
                .starts_with("apply-resolved-")));
    }

    #[test]
    fn keep_current_preserves_local_after_and_resolves() {
        let root = TempDir::new("rec");
        let parent = TempDir::new("keep-parent");
        let (config, subject, _, after) = pending_fixture(&root, &parent, "0.5", "0.7");
        fs::write(
            config.join("WindowsClient/GameUserSettings.ini"),
            b"MouseSensitivity=0.7\n",
        )
        .unwrap();
        assert_eq!(crate::profiles::file_map(&config).unwrap(), after);
        resolve_at(root.path(), &config, &subject, "A", "keep_current").unwrap();
        assert_eq!(crate::profiles::file_map(&config).unwrap(), after);
        assert!(!root.path().join(PENDING).exists());
    }

    #[test]
    fn keep_current_rejects_divergent_or_conflicting_state_without_touching_config() {
        let root = TempDir::new("rec");
        let parent = TempDir::new("keep-parent");
        let (config, subject, before, _) = pending_fixture(&root, &parent, "0.5", "0.7");
        // Nuvem divergente: nada é alterado.
        assert!(resolve_at(root.path(), &config, &subject, "X", "keep_current").is_err());
        assert_eq!(crate::profiles::file_map(&config).unwrap(), before);
        assert!(root.path().join(PENDING).exists());
        // Estado local divergente: recusa e mantém o journal.
        fs::write(config.join("WindowsClient/GameUserSettings.ini"), b"MouseSensitivity=0.9\n")
            .unwrap();
        let divergent = crate::profiles::file_map(&config).unwrap();
        assert!(resolve_at(root.path(), &config, &subject, "B", "keep_current").is_err());
        assert_eq!(crate::profiles::file_map(&config).unwrap(), divergent);
        assert!(root.path().join(PENDING).exists());
        assert!(!fs::read_dir(parent.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .any(|e| e.file_name().to_string_lossy().starts_with("Config-preserved-")));
    }

    #[test]
    fn keep_cloud_step_decides_rollback_only_for_before_local_with_after_cloud() {
        let mut before = FileMap::new();
        before.insert(PathBuf::from("a.ini"), (3, "h1".into()));
        let mut after = FileMap::new();
        after.insert(PathBuf::from("a.ini"), (3, "h2".into()));
        let record = Record {
            version: 3,
            subject: "x".into(),
            before_cloud: "B".into(),
            after_cloud: "A".into(),
            before_local: before.clone(),
            after_local: after.clone(),
            stage_dir: None,
            original_dir: None,
        };
        assert_eq!(
            keep_cloud_step(&record, Some(LocalState::Before), "B").unwrap(),
            KeepCloudStep::Keep
        );
        assert_eq!(
            keep_cloud_step(&record, Some(LocalState::Before), "A").unwrap(),
            KeepCloudStep::Rollback
        );
        assert_eq!(
            keep_cloud_step(&record, Some(LocalState::After), "A").unwrap(),
            KeepCloudStep::Keep
        );
        assert!(keep_cloud_step(&record, Some(LocalState::After), "B").is_err());
        assert!(keep_cloud_step(&record, Some(LocalState::Before), "X").is_err());
        assert!(keep_cloud_step(&record, None, "B").is_err());
    }

    #[test]
    fn live_availability_only_offers_verifiable_actions() {
        let root = TempDir::new("rec");
        let parent = TempDir::new("keep-parent");
        let (config, _, _, after) = pending_fixture(&root, &parent, "0.5", "0.7");
        let pending = root.path().join(PENDING);
        let record = read_record(&pending).unwrap();
        // Estado local anterior + nuvem anterior: restaurar e manter disponíveis.
        let (restore, keep, complete, blocked) =
            live_availability(&record, &config, &pending, "B");
        assert!(restore && keep && !complete && blocked.is_none());
        // Nuvem já atualizada com local anterior: manter faz rollback; concluir
        // também é possível porque o stage íntegro permite finalizar o commit.
        let (restore, keep, complete, blocked) =
            live_availability(&record, &config, &pending, "A");
        assert!(restore && keep && complete && blocked.is_none());
        // Nuvem divergente: nenhuma ação segura, bloqueio reportado.
        let (restore, keep, complete, blocked) =
            live_availability(&record, &config, &pending, "X");
        assert!(!restore && !keep && !complete);
        assert_eq!(blocked, Some("cloud_mismatch"));
        // Local posterior + nuvem posterior: manter resolve sem alterar arquivos.
        fs::write(
            config.join("WindowsClient/GameUserSettings.ini"),
            b"MouseSensitivity=0.7\n",
        )
        .unwrap();
        assert_eq!(crate::profiles::file_map(&config).unwrap(), after);
        let (_, keep, complete, blocked) =
            live_availability(&record, &config, &pending, "A");
        assert!(keep && complete && blocked.is_none());
    }

    struct Fixture {
        config: PathBuf,
        subject: String,
        before: FileMap,
        after: FileMap,
        stage_name: String,
        original_name: String,
    }

    impl Fixture {
        fn apply_after(&self) {
            fs::write(
                self.config.join("WindowsClient/GameUserSettings.ini"),
                b"MouseSensitivity=0.7\n",
            )
            .unwrap();
        }
    }

    fn full_fixture(root: &TempDir, parent: &TempDir, with_original: bool) -> Fixture {
        let config = parent.path().join("Config");
        let ini = config.join("WindowsClient").join("GameUserSettings.ini");
        fs::create_dir_all(ini.parent().unwrap()).unwrap();
        fs::write(&ini, b"MouseSensitivity=0.5\n").unwrap();
        let before = crate::profiles::file_map(&config).unwrap();
        let stage_name = format!("Config-stage-{}", Uuid::new_v4());
        let stage = parent.path().join(&stage_name);
        fs::create_dir_all(stage.join("WindowsClient")).unwrap();
        fs::write(
            stage.join("WindowsClient/GameUserSettings.ini"),
            b"MouseSensitivity=0.7\n",
        )
        .unwrap();
        let after = crate::profiles::file_map(&stage).unwrap();
        let original_name = format!("Config-old-{}", Uuid::new_v4());
        if with_original {
            crate::profiles::copy_tree(&config, &parent.path().join(&original_name)).unwrap();
        }
        let subject = Uuid::new_v4().to_string();
        begin_at(
            root.path(),
            &config,
            &subject,
            "B",
            "A",
            &before,
            &after,
            Some(&stage_name),
            Some(&original_name),
        )
        .unwrap();
        Fixture {
            config,
            subject,
            before,
            after,
            stage_name,
            original_name,
        }
    }

    fn dirs_with_prefix(parent: &Path, prefix: &str) -> Vec<PathBuf> {
        fs::read_dir(parent)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().starts_with(prefix))
            .map(|e| e.path())
            .collect()
    }

    fn sample_record(
        version: u8,
        subject: &str,
        before_cloud: &str,
        after_cloud: &str,
    ) -> Record {
        let mut before = FileMap::new();
        before.insert(PathBuf::from("a.ini"), (3, "h1".into()));
        let mut after = FileMap::new();
        after.insert(PathBuf::from("a.ini"), (3, "h2".into()));
        Record {
            version,
            subject: subject.into(),
            before_cloud: before_cloud.into(),
            after_cloud: after_cloud.into(),
            before_local: before,
            after_local: after,
            stage_dir: None,
            original_dir: None,
        }
    }

    #[test]
    fn keep_cloud_step_keeps_when_before_and_after_clouds_are_semantically_equal() {
        let record = {
            let mut r = sample_record(3, &Uuid::new_v4().to_string(), "SAME", "SAME");
            r.before_local.insert(PathBuf::from("a.ini"), (3, "h1".into()));
            r
        };
        // Nuvem já igual aos dois snapshots: não faz rollback desnecessário.
        assert_eq!(
            keep_cloud_step(&record, Some(LocalState::Before), "SAME").unwrap(),
            KeepCloudStep::Keep
        );
        assert_eq!(
            keep_cloud_step(&record, Some(LocalState::After), "SAME").unwrap(),
            KeepCloudStep::Keep
        );
    }

    #[test]
    fn resolve_at_keep_current_refuses_cloud_rollback_without_touching_state() {
        let root = TempDir::new("rec");
        let parent = TempDir::new("kc-parent");
        let f = full_fixture(&root, &parent, false);
        let pending = root.path().join(PENDING);
        let backup_before = crate::profiles::file_map(&pending.join("Config")).unwrap();
        // local==Before, nuvem==After: só `resolve` pode executar rollback_for.
        let error = resolve_at(root.path(), &f.config, &f.subject, "A", "keep_current")
            .unwrap_err();
        assert!(error.contains("não está coerente"), "{error}");
        assert_eq!(crate::profiles::file_map(&f.config).unwrap(), f.before);
        assert_eq!(backup_before, f.before);
        assert!(pending.join("record.json").exists());
        assert!(dirs_with_prefix(root.path(), "apply-resolved-").is_empty());
        assert!(dirs_with_prefix(parent.path(), "Config-preserved-").is_empty());
        // Nuvem desconhecida também é recusada sem alterações.
        assert!(resolve_at(root.path(), &f.config, &f.subject, "X", "keep_current").is_err());
        assert_eq!(crate::profiles::file_map(&f.config).unwrap(), f.before);
        assert!(pending.exists());
    }

    #[test]
    fn resolve_at_keep_current_refuses_after_local_with_before_cloud() {
        let root = TempDir::new("rec");
        let parent = TempDir::new("kc-parent");
        let f = full_fixture(&root, &parent, false);
        let pending = root.path().join(PENDING);
        let record = read_record(&pending).unwrap();
        f.apply_after();
        assert_eq!(crate::profiles::file_map(&f.config).unwrap(), f.after);
        // Decisão fail-closed: não empurra after_cloud para a nuvem.
        let error = resolve_at(root.path(), &f.config, &f.subject, "B", "keep_current")
            .unwrap_err();
        assert!(error.contains("não está coerente"), "{error}");
        assert_eq!(crate::profiles::file_map(&f.config).unwrap(), f.after);
        assert!(pending.exists());
        assert_eq!(
            crate::profiles::file_map(&pending.join("Config")).unwrap(),
            f.before
        );
        assert!(dirs_with_prefix(root.path(), "apply-resolved-").is_empty());
        assert!(dirs_with_prefix(parent.path(), "Config-preserved-").is_empty());
        // A verificação ao vivo também não oferece "manter", mas oferece restaurar.
        let (restore, keep, complete, blocked) =
            live_availability(&record, &f.config, &pending, "B");
        assert!(restore && !keep && !complete && blocked.is_none());
    }

    #[test]
    fn complete_after_accepts_identical_before_and_after_snapshots() {
        let root = TempDir::new("rec");
        let config = TempDir::new("cfg");
        config_with_file(config.path());
        let subject = Uuid::new_v4().to_string();
        let before = crate::profiles::file_map(config.path()).unwrap();
        let after = before.clone();
        begin_at(
            root.path(),
            config.path(),
            &subject,
            "SAME",
            "SAME",
            &before,
            &after,
            None,
            None,
        )
        .unwrap();
        // Reaplicar o mesmo perfil: before == after; concluir deve ser aceito.
        resolve_at(
            root.path(),
            config.path(),
            &subject,
            "SAME",
            "complete_after",
        )
        .unwrap();
        assert_eq!(crate::profiles::file_map(config.path()).unwrap(), after);
        assert!(!root.path().join(PENDING).exists());
    }

    #[test]
    fn complete_after_installs_stage_over_before_local_and_preserves_it() {
        let root = TempDir::new("rec");
        let parent = TempDir::new("rec-parent");
        let f = full_fixture(&root, &parent, false);
        let pending = root.path().join(PENDING);
        let record = read_record(&pending).unwrap();
        // Local ainda em before, nuvem já em after, stage íntegro: disponível.
        let (restore, keep, complete, blocked) =
            live_availability(&record, &f.config, &pending, "A");
        assert!(restore && keep && complete && blocked.is_none());
        resolve_at(root.path(), &f.config, &f.subject, "A", "complete_after").unwrap();
        assert_eq!(crate::profiles::file_map(&f.config).unwrap(), f.after);
        assert!(!pending.exists());
        let preserved = dirs_with_prefix(parent.path(), "Config-preserved-");
        assert_eq!(preserved.len(), 1);
        assert_eq!(
            crate::profiles::file_map(&preserved[0]).unwrap(),
            f.before
        );
    }

    #[test]
    fn complete_after_rejects_divergent_local_without_replacing_it() {
        let root = TempDir::new("rec");
        let parent = TempDir::new("rec-parent");
        let f = full_fixture(&root, &parent, false);
        fs::write(
            f.config.join("WindowsClient/GameUserSettings.ini"),
            b"MouseSensitivity=0.9\n",
        )
        .unwrap();
        let divergent = crate::profiles::file_map(&f.config).unwrap();
        let error =
            resolve_at(root.path(), &f.config, &f.subject, "A", "complete_after").unwrap_err();
        assert!(error.contains("divergiu"), "{error}");
        assert_eq!(crate::profiles::file_map(&f.config).unwrap(), divergent);
        assert!(root.path().join(PENDING).exists());
        assert!(dirs_with_prefix(parent.path(), "Config-preserved-").is_empty());
        assert!(dirs_with_prefix(parent.path(), "Config-recovery-").is_empty());
        assert!(parent.path().join(&f.stage_name).exists());
    }

    #[test]
    fn reconcile_resolves_after_state_and_cleans_matching_orphans() {
        let root = TempDir::new("rec");
        let parent = TempDir::new("rec-parent");
        let f = full_fixture(&root, &parent, false);
        // Emula commit concluído: Config -> original, stage -> Config.
        fs::rename(&f.config, parent.path().join(&f.original_name)).unwrap();
        fs::rename(parent.path().join(&f.stage_name), &f.config).unwrap();
        assert_eq!(crate::profiles::file_map(&f.config).unwrap(), f.after);
        reconcile_at(root.path(), &f.config, &f.subject, "A", false).unwrap();
        assert_eq!(crate::profiles::file_map(&f.config).unwrap(), f.after);
        assert!(!root.path().join(PENDING).exists());
        assert!(dirs_with_prefix(root.path(), "apply-resolved-").is_empty());
        // Órfão original confere com before e foi removido pelo cleanup.
        assert!(!parent.path().join(&f.original_name).exists());
    }

    #[test]
    fn reconcile_retains_resolved_only_when_requested() {
        let root = TempDir::new("rec");
        let parent = TempDir::new("rec-parent");
        let f = full_fixture(&root, &parent, false);
        reconcile_at(root.path(), &f.config, &f.subject, "B", true).unwrap();
        let resolved = dirs_with_prefix(root.path(), "apply-resolved-");
        assert_eq!(resolved.len(), 1);
        assert!(resolved[0].join("record.json").exists());
        assert_eq!(
            crate::profiles::file_map(&resolved[0].join("Config")).unwrap(),
            f.before
        );
        let root2 = TempDir::new("rec2");
        let parent2 = TempDir::new("rec-parent2");
        let f2 = full_fixture(&root2, &parent2, false);
        reconcile_at(root2.path(), &f2.config, &f2.subject, "B", false).unwrap();
        assert!(dirs_with_prefix(root2.path(), "apply-resolved-").is_empty());
    }

    #[test]
    fn recover_missing_config_with_after_cloud_uses_stage_and_cleans_original() {
        let root = TempDir::new("rec");
        let parent = TempDir::new("rec-parent");
        let f = full_fixture(&root, &parent, false);
        // Crash entre os dois renames: Config ausente, original=before, stage=after.
        fs::rename(&f.config, parent.path().join(&f.original_name)).unwrap();
        assert!(!f.config.exists());
        assert!(parent.path().join(&f.stage_name).exists());
        reconcile_at(root.path(), &f.config, &f.subject, "A", false).unwrap();
        assert_eq!(crate::profiles::file_map(&f.config).unwrap(), f.after);
        assert!(!root.path().join(PENDING).exists());
        assert!(!parent.path().join(&f.original_name).exists());
        assert!(!parent.path().join(&f.stage_name).exists());
    }

    #[test]
    fn recover_missing_config_refuses_when_stage_mismatches_cloud() {
        let root = TempDir::new("rec");
        let parent = TempDir::new("rec-parent");
        let f = full_fixture(&root, &parent, false);
        // Config ausente, sem original, stage=after, nuvem ainda before.
        fs::remove_dir_all(&f.config).unwrap();
        let error = reconcile_at(root.path(), &f.config, &f.subject, "B", false).unwrap_err();
        assert!(error.contains("aplicação interrompida"), "{error}");
        assert!(!f.config.exists());
        assert!(parent.path().join(&f.stage_name).exists());
        assert!(root.path().join(PENDING).exists());
    }

    #[test]
    fn legacy_v2_journal_recovers_unique_stage_but_refuses_duplicate_matches() {
        let root = TempDir::new("rec");
        let parent = TempDir::new("rec-parent");
        let config = parent.path().join("Config");
        config_with_file(&config);
        let before = crate::profiles::file_map(&config).unwrap();
        let stage_name = format!("Config-stage-{}", Uuid::new_v4());
        let stage = parent.path().join(&stage_name);
        fs::create_dir_all(stage.join("WindowsClient")).unwrap();
        fs::write(
            stage.join("WindowsClient/GameUserSettings.ini"),
            b"ResolutionSizeX=2560\n",
        )
        .unwrap();
        let after = crate::profiles::file_map(&stage).unwrap();
        let subject = Uuid::new_v4().to_string();
        begin_at(root.path(), &config, &subject, "B", "A", &before, &after, None, None).unwrap();
        // Reescreve o journal como v2 legado (sem stage_dir/original_dir).
        let pending = root.path().join(PENDING);
        let mut value = serde_json::to_value(sample_record(2, &subject, "B", "A")).unwrap();
        value["before_local"] = serde_json::to_value(&before).unwrap();
        value["after_local"] = serde_json::to_value(&after).unwrap();
        let obj = value.as_object_mut().unwrap();
        obj.remove("stage_dir");
        obj.remove("original_dir");
        fs::write(pending.join("record.json"), serde_json::to_vec(&value).unwrap()).unwrap();
        fs::remove_dir_all(&config).unwrap();
        // Match único por varredura: recupera o stage.
        reconcile_at(root.path(), &config, &subject, "A", false).unwrap();
        assert_eq!(crate::profiles::file_map(&config).unwrap(), after);
        assert!(!pending.exists());

        // Com dois stages correspondentes, a varredura é ambígua e não age.
        let root2 = TempDir::new("rec2");
        let parent2 = TempDir::new("rec-parent2");
        let config2 = parent2.path().join("Config");
        config_with_file(&config2);
        let before2 = crate::profiles::file_map(&config2).unwrap();
        let stage_name2 = format!("Config-stage-{}", Uuid::new_v4());
        let stage2 = parent2.path().join(&stage_name2);
        fs::create_dir_all(stage2.join("WindowsClient")).unwrap();
        fs::write(
            stage2.join("WindowsClient/GameUserSettings.ini"),
            b"ResolutionSizeX=2560\n",
        )
        .unwrap();
        let after2 = crate::profiles::file_map(&stage2).unwrap();
        let subject2 = Uuid::new_v4().to_string();
        begin_at(root2.path(), &config2, &subject2, "B", "A", &before2, &after2, None, None)
            .unwrap();
        let pending2 = root2.path().join(PENDING);
        let mut value2 = serde_json::to_value(sample_record(2, &subject2, "B", "A")).unwrap();
        value2["before_local"] = serde_json::to_value(&before2).unwrap();
        value2["after_local"] = serde_json::to_value(&after2).unwrap();
        let obj2 = value2.as_object_mut().unwrap();
        obj2.remove("stage_dir");
        obj2.remove("original_dir");
        fs::write(pending2.join("record.json"), serde_json::to_vec(&value2).unwrap()).unwrap();
        crate::profiles::copy_tree(&stage2, &parent2.path().join(format!("Config-stage-{}", Uuid::new_v4())))
            .unwrap();
        fs::remove_dir_all(&config2).unwrap();
        assert!(reconcile_at(root2.path(), &config2, &subject2, "A", false).is_err());
        assert!(!config2.exists());
        assert!(pending2.exists());
    }

    #[test]
    fn read_record_rejects_corrupt_invalid_and_unsafe_journals() {
        let dir = TempDir::new("journal");
        let pending = dir.path().join("pending");
        fs::create_dir_all(&pending).unwrap();
        let subject = Uuid::new_v4().to_string();
        let valid_names = format!("Config-stage-{}", Uuid::new_v4());
        let valid_original = format!("Config-old-{}", Uuid::new_v4());
        let write_value = |value: &serde_json::Value| {
            fs::write(pending.join("record.json"), serde_json::to_vec(value).unwrap()).unwrap();
            read_record(&pending)
        };
        // Malformado / ausente.
        fs::write(pending.join("record.json"), b"{not json").unwrap();
        assert!(read_record(&pending).is_err());
        fs::remove_file(pending.join("record.json")).unwrap();
        assert!(read_record(&pending).is_err());
        // Válidos: v3 com nomes esperados e v2 legado sem nomes.
        let mut ok = sample_record(3, &subject, "B", "A");
        ok.stage_dir = Some(valid_names.clone());
        ok.original_dir = Some(valid_original.clone());
        assert!(write_value(&serde_json::to_value(&ok).unwrap()).is_ok());
        assert!(write_value(&serde_json::to_value(sample_record(2, &subject, "B", "A")).unwrap()).is_ok());
        // Versão inválida.
        assert!(write_value(&serde_json::to_value(sample_record(4, &subject, "B", "A")).unwrap()).is_err());
        assert!(write_value(&serde_json::to_value(sample_record(1, &subject, "B", "A")).unwrap()).is_err());
        // Subject inválido.
        assert!(write_value(&serde_json::to_value(sample_record(3, "not-a-uuid", "B", "A")).unwrap()).is_err());
        // Nuvens vazias.
        assert!(write_value(&serde_json::to_value(sample_record(3, &subject, "", "A")).unwrap()).is_err());
        assert!(write_value(&serde_json::to_value(sample_record(3, &subject, "B", "")).unwrap()).is_err());
        // v2 com caminhos v3 é inconsistente.
        let mut bad_v2 = sample_record(2, &subject, "B", "A");
        bad_v2.stage_dir = Some(valid_names.clone());
        assert!(write_value(&serde_json::to_value(&bad_v2).unwrap()).is_err());
        // Nomes que escapam da pasta pai ou com prefixo errado.
        for bad in [
            Some("../Config-stage-x".to_string()),
            Some("Config-stage-x/y".to_string()),
            Some("Config-stage-x\\y".to_string()),
            Some("Other-x".to_string()),
            Some("".to_string()),
        ] {
            let mut record = sample_record(3, &subject, "B", "A");
            record.stage_dir = bad;
            assert!(write_value(&serde_json::to_value(&record).unwrap()).is_err());
        }
        let mut bad_original = sample_record(3, &subject, "B", "A");
        bad_original.original_dir = Some("../Config-old-x".into());
        assert!(write_value(&serde_json::to_value(&bad_original).unwrap()).is_err());
    }

    #[test]
    fn corrupt_journal_blocks_actions_but_can_be_quarantined_preserving_evidence() {
        let root = TempDir::new("rec");
        let parent = TempDir::new("parent");
        let config = parent.path().join("Config");
        config_with_file(&config);
        let pending = root.path().join(PENDING);
        fs::create_dir_all(pending.join("Config")).unwrap();
        fs::write(pending.join("record.json"), b"{corrupt").unwrap();
        fs::write(pending.join("Config/evidence.ini"), b"keep-me").unwrap();
        fs::write(pending.join("extra.txt"), b"extra-evidence").unwrap();
        assert!(reconcile_at(root.path(), &config, "any", "B", false).is_err());
        assert!(pending.exists());
        assert!(resolve_at(root.path(), &config, "any", "B", "restore_before").is_err());
        assert!(pending.exists());
        assert!(resolve_at(root.path(), &config, "any", "A", "complete_after").is_err());
        assert!(resolve_at(root.path(), &config, "any", "B", "keep_current").is_err());
        assert!(pending.exists());
        resolve_at(root.path(), &config, "any", "", "quarantine").unwrap();
        assert!(!pending.exists());
        let quarantined = dirs_with_prefix(root.path(), "apply-quarantined-");
        assert_eq!(quarantined.len(), 1);
        assert_eq!(fs::read(quarantined[0].join("record.json")).unwrap(), b"{corrupt");
        assert_eq!(
            fs::read(quarantined[0].join("Config/evidence.ini")).unwrap(),
            b"keep-me"
        );
        assert_eq!(
            fs::read(quarantined[0].join("extra.txt")).unwrap(),
            b"extra-evidence"
        );
        assert!(config.join("WindowsClient/GameUserSettings.ini").exists());
    }

    #[test]
    fn quarantine_precondition_requires_present_consistent_config() {
        let parent = TempDir::new("parent");
        let config = parent.path().join("Config");
        config_with_file(&config);
        let mut record = sample_record(3, &Uuid::new_v4().to_string(), "B", "A");
        record.before_local = crate::profiles::file_map(&config).unwrap();
        record.after_local = record.before_local.clone();
        record.after_local.insert(PathBuf::from("new.ini"), (1, "h".into()));
        assert!(quarantine_precondition(Some(&record), &config).is_ok());
        assert!(quarantine_precondition(None, &config).is_ok());
        fs::write(config.join("extra.ini"), b"x").unwrap();
        assert!(quarantine_precondition(Some(&record), &config).is_err());
        assert!(quarantine_precondition(None, &config).is_ok());
        fs::remove_dir_all(&config).unwrap();
        assert!(quarantine_precondition(Some(&record), &config).is_err());
        assert!(quarantine_precondition(None, &config).is_err());
    }

    #[test]
    fn tampered_backup_blocks_actions_and_quarantine_preserves_it() {
        let root = TempDir::new("rec");
        let parent = TempDir::new("rec-parent");
        let f = full_fixture(&root, &parent, false);
        let pending = root.path().join(PENDING);
        fs::write(
            pending.join("Config/WindowsClient/GameUserSettings.ini"),
            b"tampered\n",
        )
        .unwrap();
        let tampered = fs::read(pending.join("Config/WindowsClient/GameUserSettings.ini")).unwrap();
        let error = reconcile_at(root.path(), &f.config, &f.subject, "B", false).unwrap_err();
        assert!(error.contains("aplicação interrompida"), "{error}");
        assert!(resolve_at(root.path(), &f.config, &f.subject, "B", "restore_before").is_err());
        assert!(resolve_at(root.path(), &f.config, &f.subject, "A", "complete_after").is_err());
        assert!(resolve_at(root.path(), &f.config, &f.subject, "B", "keep_current").is_err());
        assert!(pending.exists());
        assert_eq!(crate::profiles::file_map(&f.config).unwrap(), f.before);
        assert!(dirs_with_prefix(root.path(), "apply-resolved-").is_empty());
        assert!(dirs_with_prefix(parent.path(), "Config-preserved-").is_empty());
        // Config local consistente: quarentena libera preservando o backup adulterado.
        resolve_at(root.path(), &f.config, &f.subject, "", "quarantine").unwrap();
        assert!(!pending.exists());
        let quarantined = dirs_with_prefix(root.path(), "apply-quarantined-");
        assert_eq!(quarantined.len(), 1);
        assert_eq!(
            fs::read(quarantined[0].join("Config/WindowsClient/GameUserSettings.ini")).unwrap(),
            tampered
        );
    }

    #[test]
    fn subject_mismatch_blocks_reconcile_and_resolve_without_changes() {
        let root = TempDir::new("rec");
        let parent = TempDir::new("rec-parent");
        let f = full_fixture(&root, &parent, false);
        let pending = root.path().join(PENDING);
        let other = Uuid::new_v4().to_string();
        let error = reconcile_at(root.path(), &f.config, &other, "B", false).unwrap_err();
        assert!(error.contains("aplicação interrompida"), "{error}");
        assert!(resolve_at(root.path(), &f.config, &other, "B", "restore_before").is_err());
        assert!(resolve_at(root.path(), &f.config, &other, "A", "complete_after").is_err());
        assert!(resolve_at(root.path(), &f.config, &other, "B", "keep_current").is_err());
        assert!(pending.exists());
        assert_eq!(crate::profiles::file_map(&f.config).unwrap(), f.before);
        assert_eq!(
            crate::profiles::file_map(&pending.join("Config")).unwrap(),
            f.before
        );
        assert!(dirs_with_prefix(root.path(), "apply-resolved-").is_empty());
        assert!(dirs_with_prefix(parent.path(), "Config-preserved-").is_empty());
    }

    #[test]
    fn missing_config_without_recovery_dirs_is_blocked() {
        let root = TempDir::new("rec");
        let parent = TempDir::new("parent");
        let config = parent.path().join("Config");
        config_with_file(&config);
        let subject = Uuid::new_v4().to_string();
        let before = crate::profiles::file_map(&config).unwrap();
        begin_at(root.path(), &config, &subject, "B", "A", &before, &before, None, None).unwrap();
        fs::remove_dir_all(&config).unwrap();
        let error = reconcile_at(root.path(), &config, &subject, "B", false).unwrap_err();
        assert!(error.contains("aplicação interrompida"), "{error}");
        assert!(!config.exists());
        assert!(root.path().join(PENDING).exists());
    }

    #[test]
    fn unknown_action_and_failed_begin_do_not_modify_state() {
        let root = TempDir::new("rec");
        let parent = TempDir::new("rec-parent");
        let f = full_fixture(&root, &parent, false);
        let pending = root.path().join(PENDING);
        let error = resolve_at(root.path(), &f.config, &f.subject, "B", "bogus").unwrap_err();
        assert!(error.contains("desconhecida"), "{error}");
        assert_eq!(crate::profiles::file_map(&f.config).unwrap(), f.before);
        assert!(pending.exists());
        assert!(dirs_with_prefix(root.path(), "apply-resolved-").is_empty());

        // Falha antes de publicar o journal: Config intacto e nenhum pending/stage.
        let root2 = TempDir::new("rec2");
        let parent2 = TempDir::new("rec-parent2");
        let config2 = parent2.path().join("Config");
        config_with_file(&config2);
        let actual2 = crate::profiles::file_map(&config2).unwrap();
        let subject2 = Uuid::new_v4().to_string();
        let mut wrong_before = actual2.clone();
        wrong_before.insert(PathBuf::from("a.ini"), (1, "different".into()));
        let error = begin_at(
            root2.path(),
            &config2,
            &subject2,
            "B",
            "A",
            &wrong_before,
            &wrong_before,
            None,
            None,
        )
        .unwrap_err();
        assert!(error.contains("mudaram durante a preparação"), "{error}");
        assert!(!root2.path().join(PENDING).exists());
        assert!(dirs_with_prefix(root2.path(), "apply-stage-").is_empty());
        assert_eq!(crate::profiles::file_map(&config2).unwrap(), actual2);
    }

    #[test]
    fn install_verified_rejects_unverified_source_without_replacing_config() {
        let parent = TempDir::new("install-parent");
        let config = parent.path().join("Config");
        config_with_file(&config);
        let expected = crate::profiles::file_map(&config).unwrap();
        let source = parent.path().join("source");
        crate::profiles::copy_tree(&config, &source).unwrap();
        fs::write(source.join("extra.ini"), b"different").unwrap();
        let error = install_verified(&source, &expected, &config).unwrap_err();
        assert!(error.contains("Falha ao preparar"), "{error}");
        assert_eq!(crate::profiles::file_map(&config).unwrap(), expected);
        assert!(dirs_with_prefix(parent.path(), "Config-preserved-").is_empty());
        assert!(dirs_with_prefix(parent.path(), "Config-recovery-").is_empty());
        // Fonte inexistente também preserva o Config e limpa o staging.
        let missing = parent.path().join("missing");
        assert!(install_verified(&missing, &expected, &config).is_err());
        assert_eq!(crate::profiles::file_map(&config).unwrap(), expected);
        assert!(dirs_with_prefix(parent.path(), "Config-recovery-").is_empty());
    }

    #[test]
    fn cleanup_orphans_removes_only_matching_snapshot_dirs() {
        let parent = TempDir::new("cleanup");
        let config = parent.path().join("Config");
        config_with_file(&config);
        let before = crate::profiles::file_map(&config).unwrap();
        let mut after = before.clone();
        after.insert(PathBuf::from("new.ini"), (1, "h".into()));
        let mut record = sample_record(3, &Uuid::new_v4().to_string(), "B", "A");
        record.before_local = before.clone();
        record.after_local = after.clone();
        record.original_dir = Some("Config-old-recorded".into());
        record.stage_dir = Some("Config-stage-recorded".into());
        let original = parent.path().join("Config-old-recorded");
        crate::profiles::copy_tree(&config, &original).unwrap();
        let stage = parent.path().join("Config-stage-recorded");
        fs::create_dir_all(stage.join("WindowsClient")).unwrap();
        fs::write(
            stage.join("WindowsClient/GameUserSettings.ini"),
            b"ResolutionSizeX=1920\n",
        )
        .unwrap();
        fs::write(stage.join("new.ini"), b"n").unwrap();
        // Ajusta o mapa esperado ao conteúdo real do stage.
        record.after_local = crate::profiles::file_map(&stage).unwrap();
        let unrelated = parent.path().join("Config-old-unrelated");
        crate::profiles::copy_tree(&config, &unrelated).unwrap();
        cleanup_orphans(&record, &config);
        assert!(!original.exists());
        assert!(!stage.exists());
        assert!(unrelated.exists());
        assert!(config.exists());
        // Diretório divergente no caminho registrado nunca é removido.
        fs::create_dir_all(stage.join("WindowsClient")).unwrap();
        fs::write(stage.join("WindowsClient/GameUserSettings.ini"), b"other").unwrap();
        cleanup_orphans(&record, &config);
        assert!(stage.exists());
        assert!(unrelated.exists());
    }

    #[test]
    fn shared_lock_excludes_concurrent_recovery_operations() {
        let root = TempDir::new("recovery-lock");
        let first = crate::storage_lock::acquire_at(root.path(), "riot.lock").unwrap();
        let error = crate::storage_lock::acquire_at(root.path(), "riot.lock").unwrap_err();
        assert!(error.contains("andamento") || error.contains("indisponível"), "{error}");
        drop(first);
        let second = crate::storage_lock::acquire_at(root.path(), "riot.lock").unwrap();
        drop(second);
        assert!(root.path().join("riot.lock").exists());
    }

    #[test]
    fn keep_current_cloud_rollback_outcome_resolves_as_before_preserving_local() {
        let root = TempDir::new("rec");
        let parent = TempDir::new("kc-parent");
        let f = full_fixture(&root, &parent, false);
        let pending = root.path().join(PENDING);
        let record = read_record(&pending).unwrap();
        // Fase 1: local=before, nuvem=after → decisão de rollback da nuvem.
        assert_eq!(
            keep_cloud_step(&record, Some(LocalState::Before), "A").unwrap(),
            KeepCloudStep::Rollback
        );
        // Fase 2 (após rollback verificado: nuvem=before): resolve_at aceita sem
        // tocar o Config e preserva a evidência em apply-resolved-*.
        resolve_at(root.path(), &f.config, &f.subject, "B", "keep_current").unwrap();
        assert_eq!(crate::profiles::file_map(&f.config).unwrap(), f.before);
        assert!(matches_expected(&record, "B", &f.before, State::Before));
        assert!(!pending.exists());
        let resolved = dirs_with_prefix(root.path(), "apply-resolved-");
        assert_eq!(resolved.len(), 1);
        assert!(resolved[0].join("record.json").exists());
        assert_eq!(
            crate::profiles::file_map(&resolved[0].join("Config")).unwrap(),
            f.before
        );
    }
}
