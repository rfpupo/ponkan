//! Semeadura do sandbox de desenvolvimento com dados 100% fictícios.
//!
//! Compilado apenas em `debug_assertions` (nunca na build pública/instalador).
//! Cria uma configuração local sintética e alguns perfis portáteis de exemplo
//! para que a janela nativa de dev tenha conteúdo sem depender de conta Riot,
//! do VALORANT instalado ou de dados reais. A integração Riot permanece
//! bloqueada em dev (ver `riot::session` e `share::short::network_allowed`).
use serde_json::{json, Value};
use std::fs;

const SANDBOX_INI: &str = "[/Script/ShooterGame.ShooterGameUserSettings]\n\
ResolutionSizeX=1920\n\
ResolutionSizeY=1080\n\
FrameRateLimit=0.000000\n\
PreferredFullscreenMode=1\n\
bUseVSync=False\n\
[ScalabilityGroups]\n\
sg.ViewDistanceQuality=3\n\
sg.AntiAliasingQuality=3\n\
sg.ShadowQuality=3\n\
sg.TextureQuality=3\n\
sg.EffectsQuality=3\n\
sg.FoliageQuality=3\n\
sg.ShadingQuality=3\n";

/// Grava o INI sintético apenas quando ausente (nunca sobrescreve dados).
fn seed_ini(path: &std::path::Path) -> Result<(), String> {
    if path.exists() {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::write(path, SANDBOX_INI).map_err(|e| e.to_string())
}

/// Garante o sandbox fictício. Idempotente: só semeia quando a biblioteca dev
/// está vazia. Não consulta rede nem dados reais. No Dev Live não faz nada
/// (jamais cria/sobrescreve configuração real ou arquivos de sandbox).
pub(crate) fn ensure_sandbox() -> Result<(), String> {
    if !crate::dev_env::is_sandbox() {
        return Ok(());
    }
    let config = crate::profiles::config_root()?;
    let ini = config.join("WindowsClient").join("GameUserSettings.ini");
    seed_ini(&ini)?;
    // Conta sintética correspondente ao subject simulado: o fluxo real de
    // captura/aplicação exige um diretório de conta na árvore Config.
    seed_ini(
        &config
            .join(crate::sandbox_riot::SANDBOX_SUBJECT)
            .join("WindowsClient")
            .join("GameUserSettings.ini"),
    )?;
    // Estado Riot simulado (conta, nuvem, jogo aberto, falhas) do sandbox.
    // Se o arquivo já existir com nuvem vazia (criado por alguma leitura antes
    // da semeadura), completa a nuvem inicial sem sobrescrever o resto.
    let state_path = crate::sandbox_riot::state_path()?;
    if !state_path.exists() {
        let state = crate::sandbox_riot::SandboxState::with_cloud(
            crate::sandbox_riot::initial_cloud()?,
        );
        crate::sandbox_riot::save_at(&state_path, &state)?;
    } else if let Ok(mut state) = crate::sandbox_riot::load_at(&state_path) {
        if state.cloud.is_empty() {
            state.cloud = crate::sandbox_riot::initial_cloud()?;
            crate::sandbox_riot::save_at(&state_path, &state)?;
        }
    }
    if !crate::profiles::list()?.is_empty() {
        return Ok(());
    }
    for (name, sensitivity) in [
        ("Sandbox — Competitivo", 0.35),
        ("Sandbox — Casual", 0.5),
        ("Sandbox — Portátil", 0.42),
    ] {
        let cloud: Value = json!({
            "floatSettings": [
                { "settingEnum": "EAresFloatSettingName::MouseSensitivity", "value": sensitivity }
            ],
            "boolSettings": [],
            "intSettings": [],
            "stringSettings": [],
            "actionMappings": []
        });
        let package = crate::portable::dev_package(name, &cloud, SANDBOX_INI.as_bytes())?;
        crate::portable::import(&package, name.to_string())?;
    }
    Ok(())
}
