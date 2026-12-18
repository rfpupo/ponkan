//! Backend Riot SIMULADO para o Dev Sandbox (somente `debug_assertions`).
//!
//! Substitui apenas as dependências externas (sessão/identidade Riot e nuvem de
//! configurações). Todo o restante — captura, aplicação, journal, locks,
//! recuperação, merge e validação — é a lógica real do aplicativo operando sobre
//! a configuração local do sandbox (`PonkanDevData/sandbox/Config`).
//!
//! O estado simulado é persistente (`sandbox/riot-state.json`) e suporta:
//! conta atual (troca de conta), nuvem atual, jogo aberto, indisponibilidade da
//! Riot e falhas de escrita (antes ou depois de persistir, ou sem confirmação).
//! Compilado apenas em builds de desenvolvimento: nunca existe na build pública.
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};

use crate::portable::encode_share_cloud;
use crate::riot::Session;

pub(crate) const SANDBOX_SUBJECT: &str = "00000000-0000-4000-8000-000000000001";
const UNAVAILABLE: &str = "A integração Riot está indisponível (simulação do sandbox de desenvolvimento).";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct SandboxState {
    pub version: u32,
    /// Subject (UUID sintético) da conta atualmente "conectada".
    pub subject: String,
    /// Nuvem atual (mesmo formato do blob real: base64+deflate de JSON).
    pub cloud: String,
    /// Simula o VALORANT aberto (bloqueia escritas como no aplicativo real).
    pub game_open: bool,
    /// Simula indisponibilidade da Riot (sessão e nuvem falham).
    pub riot_unavailable: bool,
    /// Simula falha de escrita antes de persistir.
    pub fail_writes: bool,
    /// Simula falha de escrita DEPOIS de persistir (escrita parcial).
    pub fail_writes_after_persist: bool,
    /// Simula servidor aceitando a escrita mas divergindo na releitura.
    pub write_confirm_mismatch: bool,
}

impl Default for SandboxState {
    fn default() -> Self {
        Self {
            version: 1,
            subject: SANDBOX_SUBJECT.to_string(),
            cloud: String::new(),
            game_open: false,
            riot_unavailable: false,
            fail_writes: false,
            fail_writes_after_persist: false,
            write_confirm_mismatch: false,
        }
    }
}

impl SandboxState {
    pub(crate) fn with_cloud(cloud: String) -> Self {
        Self {
            cloud,
            ..Self::default()
        }
    }
}

pub(crate) fn state_path() -> Result<PathBuf, String> {
    if let Some(p) = std::env::var_os("PONKAN_SANDBOX_STATE") {
        return Ok(PathBuf::from(p));
    }
    Ok(crate::profiles::data_root()?
        .join("sandbox")
        .join("riot-state.json"))
}

/// Lê o estado simulado. Cria o estado inicial (com nuvem vazia) quando ainda
/// não existe; nunca lê dados reais.
pub(crate) fn load() -> Result<SandboxState, String> {
    load_at(&state_path()?)
}

pub(crate) fn load_at(path: &Path) -> Result<SandboxState, String> {
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map_err(|_| "Estado do sandbox de desenvolvimento inválido.".to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let state = SandboxState::default();
            save_at(path, &state)?;
            Ok(state)
        }
        Err(e) => Err(format!("Falha ao ler estado do sandbox: {e}")),
    }
}

pub(crate) fn save_at(path: &Path, state: &SandboxState) -> Result<(), String> {
    crate::trash::atomic_json(path, state)
}

/// Substitui o estado simulado de forma atômica.
pub(crate) fn save(state: &SandboxState) -> Result<(), String> {
    save_at(&state_path()?, state)
}

pub(crate) fn game_open() -> Result<bool, String> {
    Ok(load()?.game_open)
}

fn session_from(state: &SandboxState) -> Session {
    Session {
        access: "sandbox-access".to_string(),
        entitlement: "sandbox-entitlement".to_string(),
        subject: Some(state.subject.clone()),
    }
}

pub(crate) fn session() -> Result<Session, String> {
    session_for(&load()?)
}

fn session_for(state: &SandboxState) -> Result<Session, String> {
    if state.riot_unavailable {
        return Err(UNAVAILABLE.into());
    }
    Ok(session_from(state))
}

pub(crate) fn assert_current_session(old: &Session) -> Result<(), String> {
    let state = load()?;
    if state.riot_unavailable {
        return Err(UNAVAILABLE.into());
    }
    if old.subject.as_deref() != Some(state.subject.as_str()) {
        return Err("A conta Riot mudou ou não pôde ser confirmada".into());
    }
    Ok(())
}

pub(crate) fn read_for(_session: &Session) -> Result<String, String> {
    let state = load()?;
    if state.riot_unavailable {
        return Err(UNAVAILABLE.into());
    }
    if state.cloud.is_empty() {
        return Err("Nuvem Riot retornou configurações vazias".into());
    }
    Ok(state.cloud.clone())
}

pub(crate) fn write_for(session: &Session, data: &str) -> Result<(), String> {
    if data.is_empty() {
        return Err("Backup da nuvem vazio".into());
    }
    assert_current_session(session)?;
    crate::profiles::require_game_closed()?;
    let mut state = load()?;
    if state.fail_writes {
        return Err("Não foi possível salvar na nuvem Riot (falha simulada no sandbox).".into());
    }
    state.cloud = data.to_string();
    save(&state)?;
    if state.fail_writes_after_persist {
        return Err("Falha simulada após gravar a nuvem (sandbox).".into());
    }
    // Mesma verificação do backend real: relê e compara em vez de confiar no
    // retorno da escrita.
    let persisted = if state.write_confirm_mismatch {
        // Servidor "divergente": a releitura não corresponde ao que foi enviado.
        encode_share_cloud(
            &serde_json::json!({
                "floatSettings": [],
                "boolSettings": [],
                "intSettings": [],
                "stringSettings": [],
                "actionMappings": [],
                "sandboxDiverged": true
            }),
        )?
    } else {
        read_for(session)?
    };
    if !crate::riot::cloud_equals(&persisted, data) {
        return Err("A nuvem não confirmou o perfil restaurado".into());
    }
    Ok(())
}

pub(crate) async fn rollback_for(
    session: &Session,
    before: &str,
    intended: &str,
) -> Result<(), String> {
    crate::profiles::require_game_closed()?;
    assert_current_session(session)?;
    let current = read_for(session)?;
    if crate::riot::rollback_decision(before, intended, &current)? {
        assert_current_session(session)?;
        crate::profiles::require_game_closed()?;
        write_for(session, before)?;
    }
    Ok(())
}

/// Nuvem sintética inicial compatível com a configuração semeada.
pub(crate) fn initial_cloud() -> Result<String, String> {
    encode_share_cloud(&serde_json::json!({
        "floatSettings": [
            { "settingEnum": "EAresFloatSettingName::MouseSensitivity", "value": 0.35 },
            { "settingEnum": "EAresFloatSettingName::MouseSensitivityADS", "value": 0.8 }
        ],
        "boolSettings": [
            { "settingEnum": "EAresBoolSettingName::LeftHanded", "value": false }
        ],
        "intSettings": [],
        "stringSettings": [],
        "actionMappings": []
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TempDir;

    #[test]
    fn state_roundtrip_and_defaults() {
        let dir = TempDir::new("sandbox-state");
        let path = dir.path().join("state.json");
        let initial = load_at(&path).unwrap();
        assert_eq!(initial.subject, SANDBOX_SUBJECT);
        assert!(!initial.game_open && !initial.riot_unavailable);
        let mut next = initial.clone();
        next.game_open = true;
        next.cloud = "abc".into();
        save_at(&path, &next).unwrap();
        assert_eq!(load_at(&path).unwrap(), next);
    }

    #[test]
    fn unavailable_session_and_cloud_fail_cleanly() {
        let mut state = SandboxState::with_cloud(initial_cloud().unwrap());
        state.riot_unavailable = true;
        let Err(error) = session_for(&state) else {
            panic!("sessão deveria falhar no sandbox indisponível");
        };
        assert!(error.contains("indisponível"));
    }
}
