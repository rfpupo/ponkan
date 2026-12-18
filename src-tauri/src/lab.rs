//! Laboratório permanente de validação do pon//kan (somente testes).
//!
//! Executa os fluxos REAIS do aplicativo (comandos, journal, locks, merge,
//! recuperação) contra o Dev Sandbox simulado, com diretórios temporários
//! isolados. Nunca lê/escreve dados reais do VALORANT, da conta Riot ou da
//! versão publicada.
//!
//! Execução recomendada: `node scripts/lab.mjs <fast|sandbox|integration|matrix|recovery|compat>`
//! (os scripts passam `--test-threads=1`, pois alguns testes ajustam variáveis
//! de ambiente do processo para isolar a raiz de dados).
use crate::testutil::TempDir;
use serde_json::{json, Value};
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::MutexGuard;
use tauri::async_runtime::block_on;

use crate::testutil::ENV_LOCK;

const SUBJECT: &str = crate::sandbox_riot::SANDBOX_SUBJECT;
const OTHER_SUBJECT: &str = "00000000-0000-4000-8000-000000000002";
const ENV_KEYS: [&str; 6] = [
    "PONKAN_DATA_ROOT",
    "PONKAN_CONFIG_ROOT",
    "PONKAN_LOCKS_ROOT",
    "PONKAN_SANDBOX_STATE",
    "PONKAN_ENV",
    "PONKAN_DEV_ALLOW_NETWORK",
];

/// Ambiente isolado do laboratório: raiz de dados temporária + estado sandbox.
struct Lab {
    _guard: MutexGuard<'static, ()>,
    dir: TempDir,
    data: PathBuf,
    saved: Vec<(&'static str, Option<OsString>)>,
}

impl Lab {
    fn new(tag: &str) -> Self {
        let guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = TempDir::new(&format!("lab-{tag}"));
        let data = dir.path().join("data");
        fs::create_dir_all(&data).unwrap();
        let saved: Vec<(&'static str, Option<OsString>)> =
            ENV_KEYS.iter().map(|k| (*k, std::env::var_os(k))).collect();
        for key in ENV_KEYS {
            std::env::remove_var(key);
        }
        std::env::set_var("PONKAN_DATA_ROOT", &data);
        Self {
            _guard: guard,
            dir,
            data,
            saved,
        }
    }

    fn data(&self) -> &Path {
        &self.data
    }

    fn config(&self) -> PathBuf {
        self.data.join("sandbox").join("Config")
    }

    fn state_path(&self) -> PathBuf {
        self.data.join("sandbox").join("riot-state.json")
    }

    fn locks(&self) -> PathBuf {
        self.data.join("locks")
    }

    fn ini_text(sensitivity: f64) -> String {
        format!(
            "[/Script/ShooterGame.ShooterGameUserSettings]\r\n\
             MouseSensitivity={sensitivity}\r\n\
             ResolutionSizeX=1920\r\n\
             ResolutionSizeY=1080\r\n\
             FrameRateLimit=144.000000\r\n\
             PreferredFullscreenMode=1\r\n\
             bUseVSync=False\r\n\
             [ScalabilityGroups]\r\n\
             sg.ViewDistanceQuality=3\r\n\
             sg.AntiAliasingQuality=3\r\n\
             sg.ShadowQuality=3\r\n\
             sg.GlobalIlluminationQuality=3\r\n\
             sg.ReflectionQuality=3\r\n\
             sg.PostProcessQuality=3\r\n\
             sg.TextureQuality=3\r\n\
             sg.EffectsQuality=3\r\n\
             sg.FoliageQuality=3\r\n\
             sg.ShadingQuality=3\r\n"
        )
    }

    fn cloud_blob(sensitivity: f64) -> String {
        crate::portable::encode_share_cloud(&json!({
            "floatSettings": [
                { "settingEnum": "EAresFloatSettingName::MouseSensitivity", "value": sensitivity },
                { "settingEnum": "EAresFloatSettingName::MouseSensitivityADS", "value": 0.8 },
                { "settingEnum": "EAresFloatSettingName::OverallVolume", "value": 0.5 }
            ],
            "boolSettings": [
                { "settingEnum": "EAresBoolSettingName::LeftHanded", "value": false },
                { "settingEnum": "EAresBoolSettingName::ShowBlood", "value": true }
            ],
            "intSettings": [],
            "stringSettings": [],
            "actionMappings": []
        }))
        .unwrap()
    }

    fn write_ini(&self, sensitivity: f64) {
        let config = self.config();
        for path in [
            config.join("WindowsClient").join("GameUserSettings.ini"),
            config
                .join(SUBJECT)
                .join("WindowsClient")
                .join("GameUserSettings.ini"),
        ] {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, Self::ini_text(sensitivity)).unwrap();
        }
    }

    fn write_account_ini(&self, account: &str, sensitivity: f64) {
        let path = self
            .config()
            .join(account)
            .join("WindowsClient")
            .join("GameUserSettings.ini");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, Self::ini_text(sensitivity)).unwrap();
    }

    fn seed(&self, sensitivity: f64) {
        self.write_ini(sensitivity);
        self.save_state(crate::sandbox_riot::SandboxState::with_cloud(Self::cloud_blob(
            sensitivity,
        )));
    }

    fn save_state(&self, state: crate::sandbox_riot::SandboxState) {
        if let Some(parent) = self.state_path().parent() {
            fs::create_dir_all(parent).unwrap();
        }
        crate::sandbox_riot::save_at(&self.state_path(), &state).unwrap();
    }

    fn state(&self) -> crate::sandbox_riot::SandboxState {
        crate::sandbox_riot::load_at(&self.state_path()).unwrap()
    }

    fn set_state(&self, change: impl FnOnce(&mut crate::sandbox_riot::SandboxState)) {
        let mut state = self.state();
        change(&mut state);
        self.save_state(state);
    }

    fn config_map(&self) -> crate::apply_recovery::FileMap {
        crate::profiles::file_map(&self.config()).unwrap()
    }

    fn read_ini(&self, account: Option<&str>) -> String {
        let path = match account {
            Some(a) => self
                .config()
                .join(a)
                .join("WindowsClient")
                .join("GameUserSettings.ini"),
            None => self.config().join("WindowsClient").join("GameUserSettings.ini"),
        };
        fs::read_to_string(path).unwrap_or_default()
    }

    fn cloud_sensitivity(&self) -> f64 {
        let blob = self.state().cloud;
        let cloud: Value = crate::portable::decode_share_cloud(&blob).unwrap();
        cloud["floatSettings"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["settingEnum"] == "EAresFloatSettingName::MouseSensitivity")
            .and_then(|f| f["value"].as_f64())
            .unwrap()
    }
}

impl Drop for Lab {
    fn drop(&mut self) {
        for (key, value) in self.saved.drain(..) {
            match value {
                Some(v) => std::env::set_var(key, v),
                None => std::env::remove_var(key),
            }
        }
    }
}

fn profile_id(list: &[crate::profiles::Profile], name: &str) -> String {
    list.iter()
        .find(|p| p.name == name)
        .unwrap_or_else(|| panic!("perfil {name} não encontrado"))
        .id
        .clone()
}



fn ini_sensitivity(text: &str) -> Option<f64> {
    text.lines().find_map(|l| {
        l.split_once('=')
            .and_then(|(k, v)| (k.trim() == "MouseSensitivity").then(|| v.trim().parse().ok()))
            .flatten()
    })
}

// ============================================================================
// Sandbox — fluxos completos reais (captura, aplicação, matching, falhas)
// ============================================================================
mod sandbox {
    use super::*;

    #[test]
    fn lab_sandbox_capture_and_apply_changes_local_and_cloud_state() {
        let lab = Lab::new("capture-apply");
        lab.seed(0.35);

        block_on(async {
            // Captura real (comando do app) no sandbox simulado.
            let list = crate::save_profile("Lab A".into(), None).await.unwrap();
            let a = profile_id(&list, "Lab A");

            // Estado muda: jogo/config local e nuvem.
            lab.write_ini(0.9);
            lab.set_state(|s| s.cloud = Lab::cloud_blob(0.9));
            crate::save_profile("Lab B".into(), None).await.unwrap();

            // Aplicar A deve efetivamente mudar Config e nuvem simuladas.
            crate::apply_profile(a.clone(), Some(true)).await.unwrap();
            assert_eq!(ini_sensitivity(&lab.read_ini(Some(SUBJECT))), Some(0.35));
            assert_eq!(ini_sensitivity(&lab.read_ini(None)), Some(0.35));
            assert_eq!(lab.cloud_sensitivity(), 0.35);
            // Sem journal pendente e sem stage residual.
            assert!(crate::apply_recovery_status().unwrap().is_none());
            assert!(!lab.config().parent().unwrap().join("Config-stage-x").exists());
            // Matching deve reconhecer A como atual (nuvem + arquivos relevantes).
            let matches = crate::matching_profiles().await.unwrap();
            let entry = matches.iter().find(|m| m.id == a).unwrap();
            assert_eq!(entry.state, "match", "reason={:?}", entry.reason);
        });
    }

    #[test]
    fn lab_sandbox_update_profile_captures_new_values() {
        let lab = Lab::new("update");
        lab.seed(0.4);
        block_on(async {
            let list = crate::save_profile("Atualizável".into(), None).await.unwrap();
            let id = profile_id(&list, "Atualizável");
            lab.write_ini(0.6);
            lab.set_state(|s| s.cloud = Lab::cloud_blob(0.6));
            let list = crate::save_profile("Atualizável".into(), Some(id.clone())).await.unwrap();
            assert_eq!(list.len(), 1);
            let profile = crate::profiles::find(&id).unwrap();
            assert_eq!(profile.source_subject.as_deref(), Some(SUBJECT));
            let cloud = crate::portable::decode_share_cloud(&crate::profiles::cloud_for(&id).unwrap()).unwrap();
            let sensitivity = cloud["floatSettings"]
                .as_array()
                .unwrap()
                .iter()
                .find(|f| f["settingEnum"] == "EAresFloatSettingName::MouseSensitivity")
                .unwrap()["value"]
                .as_f64()
                .unwrap();
            assert_eq!(sensitivity, 0.6);
        });
    }

    #[test]
    fn lab_sandbox_game_open_blocks_apply_without_touching_state() {
        let lab = Lab::new("game-open");
        lab.seed(0.35);
        block_on(async {
            let list = crate::save_profile("Lab A".into(), None).await.unwrap();
            let a = profile_id(&list, "Lab A");
            lab.write_ini(0.9);
            lab.set_state(|s| s.cloud = Lab::cloud_blob(0.9));
            let before_local = lab.config_map();
            let before_cloud = lab.state().cloud;
            lab.set_state(|s| s.game_open = true);

            let error = crate::apply_profile(a, Some(true)).await.unwrap_err();
            assert!(error.contains("Feche o VALORANT"), "{error}");
            assert_eq!(lab.config_map(), before_local, "Config não pode mudar com jogo aberto");
            assert_eq!(lab.state().cloud, before_cloud, "nuvem não pode mudar com jogo aberto");
            assert!(crate::apply_recovery_status().unwrap().is_none());
        });
    }

    #[test]
    fn lab_sandbox_riot_unavailable_fails_cleanly() {
        let lab = Lab::new("riot-down");
        lab.seed(0.35);
        block_on(async {
            let list = crate::save_profile("Lab A".into(), None).await.unwrap();
            let a = profile_id(&list, "Lab A");
            let before_local = lab.config_map();
            let before_cloud = lab.state().cloud;
            lab.set_state(|s| {
                s.riot_unavailable = true;
                s.cloud = Lab::cloud_blob(0.9);
            });
            let save_error = crate::save_profile("Novo".into(), None).await.unwrap_err();
            assert!(save_error.contains("indisponível"), "{save_error}");
            let apply_error = crate::apply_profile(a, Some(true)).await.unwrap_err();
            assert!(apply_error.contains("indisponível"), "{apply_error}");
            assert_eq!(lab.config_map(), before_local);
            assert_eq!(lab.state().cloud, Lab::cloud_blob(0.9));
            // Matching não derruba o app: perfis nativos ficam "unavailable".
            let matches = crate::matching_profiles().await.unwrap();
            assert!(matches.iter().all(|m| m.state == "unavailable"));
            assert!(before_cloud != lab.state().cloud);
        });
    }

    #[test]
    fn lab_sandbox_write_failure_before_persist_keeps_state_and_resolves() {
        let lab = Lab::new("fail-write");
        lab.seed(0.35);
        block_on(async {
            let list = crate::save_profile("Lab A".into(), None).await.unwrap();
            let a = profile_id(&list, "Lab A");
            lab.write_ini(0.9);
            lab.set_state(|s| s.cloud = Lab::cloud_blob(0.9));
            let before_local = lab.config_map();
            let before_cloud = lab.state().cloud;
            lab.set_state(|s| s.fail_writes = true);

            let error = crate::apply_profile(a, Some(true)).await.unwrap_err();
            assert!(error.contains("falha simulada"), "{error}");
            assert_eq!(lab.config_map(), before_local);
            assert_eq!(lab.state().cloud, before_cloud);
            let status = crate::apply_recovery_status().unwrap();
            assert!(status.is_none(), "journal deve ser reconciliado quando nada mudou: {}", status_text(&status));
        });
    }

    #[test]
    fn lab_sandbox_write_failure_after_persist_requires_verified_recovery() {
        let lab = Lab::new("fail-after");
        lab.seed(0.35);
        block_on(async {
            let list = crate::save_profile("Lab A".into(), None).await.unwrap();
            let a = profile_id(&list, "Lab A");
            lab.write_ini(0.9);
            lab.set_state(|s| s.cloud = Lab::cloud_blob(0.9));
            let before_local = lab.config_map();
            lab.set_state(|s| s.fail_writes_after_persist = true);

            let error = crate::apply_profile(a, Some(true)).await.unwrap_err();
            assert!(error.contains("Falha simulada") || error.contains("Recuperação"), "{error}");
            // A escrita parcial na nuvem foi persistida e o rollback é bloqueado
            // pela mesma falha simulada: o journal permanece para recuperação.
            assert_eq!(lab.config_map(), before_local, "Config local não pode ter sido trocado");
            let status = crate::apply_recovery_status().unwrap();
            assert!(matches!(status, crate::apply_recovery::RecoveryStatus::Pending { .. }), "{}", status_text(&status));

            // Recuperação assistida explícita: nuvem volta a "before" e journal resolve.
            lab.set_state(|s| s.fail_writes_after_persist = false);
            crate::resolve_apply_recovery("restore_before".into()).await.unwrap();
            assert!(crate::apply_recovery_status().unwrap().is_none());
            assert_eq!(lab.config_map(), before_local);
            // Evidência preservada em apply-resolved-*.
            let resolved = fs::read_dir(lab.locks())
                .unwrap()
                .filter_map(|e| e.ok())
                .any(|e| e.file_name().to_string_lossy().starts_with("apply-resolved-"));
            assert!(resolved, "journal resolvido deve preservar evidência");
        });
    }

    #[test]
    fn lab_sandbox_confirm_mismatch_blocks_and_preserves_backup() {
        let lab = Lab::new("mismatch");
        lab.seed(0.35);
        block_on(async {
            let list = crate::save_profile("Lab A".into(), None).await.unwrap();
            let a = profile_id(&list, "Lab A");
            lab.write_ini(0.9);
            lab.set_state(|s| s.cloud = Lab::cloud_blob(0.9));
            let before_local = lab.config_map();
            lab.set_state(|s| s.write_confirm_mismatch = true);
            let error = crate::apply_profile(a, Some(true)).await.unwrap_err();
            assert!(error.contains("não confirmou") || error.contains("Recuperação"), "{error}");
            assert_eq!(lab.config_map(), before_local);
            // Backup emergencial foi criado antes da tentativa.
            let backups = lab.data().join("backups");
            assert!(backups.is_dir() && fs::read_dir(backups).unwrap().count() >= 1);
            lab.set_state(|s| s.write_confirm_mismatch = false);
            let status = crate::apply_recovery_status().unwrap();
            if !status.is_none() {
                crate::resolve_apply_recovery("restore_before".into()).await.unwrap();
            }
            assert!(crate::apply_recovery_status().unwrap().is_none());
        });
    }

    #[test]
    fn lab_sandbox_concurrent_apply_is_blocked_by_lock() {
        let lab = Lab::new("lock");
        lab.seed(0.35);
        block_on(async {
            let list = crate::save_profile("Lab A".into(), None).await.unwrap();
            let a = profile_id(&list, "Lab A");
            lab.write_ini(0.9);
            lab.set_state(|s| s.cloud = Lab::cloud_blob(0.9));
            let before = lab.config_map();
            let held = crate::storage_lock::acquire_game().unwrap();
            let error = crate::apply_profile(a.clone(), Some(true)).await.unwrap_err();
            assert!(error.contains("Outra operação"), "{error}");
            drop(held);
            assert_eq!(lab.config_map(), before);
            crate::apply_profile(a, Some(true)).await.unwrap();
            assert_eq!(ini_sensitivity(&lab.read_ini(Some(SUBJECT))), Some(0.35));
        });
    }

    #[test]
    fn lab_sandbox_account_switch_transfers_without_replacing_other_account() {
        let lab = Lab::new("account-switch");
        lab.seed(0.35);
        // Terceira conta já existente na configuração local do sandbox: deve
        // permanecer intocada ao aplicar um perfil da conta A na conta B.
        let third = "00000000-0000-4000-8000-000000000003";
        let third_dir = lab.config().join(third);
        fs::create_dir_all(third_dir.join("WindowsClient")).unwrap();
        fs::write(
            third_dir.join("WindowsClient/GameUserSettings.ini"),
            "[/Script/ShooterGame.ShooterGameUserSettings]\r\nMouseSensitivity=0.77\r\n",
        )
        .unwrap();
        let third_before = crate::profiles::file_map(&third_dir).unwrap();

        block_on(async {
            let list = crate::save_profile("Conta A".into(), None).await.unwrap();
            let a = profile_id(&list, "Conta A");

            // Troca de conta simulada: a conta de destino já tem sua própria
            // pasta na configuração local (como após abrir o jogo nela).
            lab.write_account_ini(OTHER_SUBJECT, 0.2);
            let source_before = crate::profiles::file_map(&lab.config().join(SUBJECT)).unwrap();
            lab.set_state(|s| {
                s.subject = OTHER_SUBJECT.into();
                s.cloud = crate::portable::encode_share_cloud(&json!({
                    "floatSettings": [
                        { "settingEnum": "EAresFloatSettingName::MouseSensitivity", "value": 0.2 }
                    ],
                    "boolSettings": [],
                    "intSettings": [],
                    "stringSettings": [],
                    "actionMappings": []
                }))
                .unwrap();
            });
            // Preview informa transferência entre contas (sem restauração integral).
            let preview = crate::apply_preview(a.clone()).await.unwrap();
            assert_eq!(preview["kind"], "native");
            assert_eq!(preview["cross_account"], true);
            assert_eq!(preview["full_restore"], false);

            crate::apply_profile(a, Some(true)).await.unwrap();
            // Árvores de outras contas permanecem exatamente preservadas.
            assert_eq!(crate::profiles::file_map(&third_dir).unwrap(), third_before);
            assert_eq!(
                crate::profiles::file_map(&lab.config().join(SUBJECT)).unwrap(),
                source_before
            );
            // A conta atual recebeu a transferência.
            assert_eq!(ini_sensitivity(&lab.read_ini(Some(OTHER_SUBJECT))), Some(0.35));
            // Nuvem: campos portáveis aplicados e campos exclusivos do destino preservados.
            let cloud: Value =
                crate::portable::decode_share_cloud(&lab.state().cloud).unwrap();
            let floats = cloud["floatSettings"].as_array().unwrap();
            assert!(floats.iter().any(|f| f["settingEnum"]
                == "EAresFloatSettingName::MouseSensitivity"
                && f["value"].as_f64() == Some(0.35)));
            assert!(floats.iter().any(|f| f["settingEnum"]
                == "EAresFloatSettingName::OverallVolume"));
        });
    }

    #[test]
    fn lab_sandbox_service_unavailable_during_recovery_reports_blocked() {
        let lab = Lab::new("retry-blocked");
        lab.seed(0.35);
        block_on(async {
            let list = crate::save_profile("Lab A".into(), None).await.unwrap();
            let a = profile_id(&list, "Lab A");
            // Simula operação interrompida com journal válido.
            seed_pending(&lab, &a, 0.35, 0.9).await;
            let status = crate::apply_recovery_status().unwrap();
            assert!(matches!(status, crate::apply_recovery::RecoveryStatus::Pending { .. }));

            lab.set_state(|s| s.riot_unavailable = true);
            let retried = crate::retry_apply_recovery().await.unwrap();
            match retried {
                crate::apply_recovery::RecoveryStatus::Pending { blocked, .. } => {
                    assert_eq!(blocked.as_deref(), Some("riot_unavailable"));
                }
                other => panic!("esperava Pending bloqueado: {}", status_text(&other)),
            }
            lab.set_state(|s| {
                s.riot_unavailable = false;
                s.game_open = true;
            });
            let retried = crate::retry_apply_recovery().await.unwrap();
            match retried {
                crate::apply_recovery::RecoveryStatus::Pending { blocked, .. } => {
                    assert_eq!(blocked.as_deref(), Some("game_open"));
                }
                other => panic!("esperava Pending bloqueado: {}", status_text(&other)),
            }
            lab.set_state(|s| s.game_open = false);
            let resolved = crate::resolve_apply_recovery("restore_before".into())
                .await
                .unwrap();
            assert!(resolved.is_none());
        });
    }

    /// Semeia um journal pendente realista: `before` = estado atual (após o
    /// commit de captura), `after` = config com sensibilidade alvo e nuvem alvo.
    async fn seed_pending(lab: &Lab, profile_id: &str, before_sens: f64, after_sens: f64) {
        let after_dir = lab.dir.path().join("pending-after");
        crate::profiles::copy_tree(&lab.config(), &after_dir).unwrap();
        for path in [
            after_dir.join("WindowsClient/GameUserSettings.ini"),
            after_dir
                .join(SUBJECT)
                .join("WindowsClient/GameUserSettings.ini"),
        ] {
            fs::write(path, Lab::ini_text(after_sens)).unwrap();
        }
        let before_local = crate::profiles::file_map(&lab.config()).unwrap();
        let after_local = crate::profiles::file_map(&after_dir).unwrap();
        let before_cloud = crate::portable::decode_share_cloud(&crate::profiles::cloud_for(profile_id).unwrap())
            .map(|_| lab.state().cloud.clone())
            .unwrap();
        let before_cloud = if before_sens == 0.35 { before_cloud } else { Lab::cloud_blob(before_sens) };
        let after_cloud = Lab::cloud_blob(after_sens);
        let session = crate::riot::session().await.unwrap();
        crate::apply_recovery::begin(
            &session,
            &before_cloud,
            &after_cloud,
            &before_local,
            &after_local,
            "Config-stage-lab",
            "Config-old-lab",
        )
        .unwrap();
    }
}

// ============================================================================
// Integração — .pkn, códigos offline, link simulado, atualização, portabilidade
// ============================================================================
mod integration {
    use super::*;

    #[test]
    fn lab_integration_pkn_export_preview_import_apply_roundtrip() {
        let lab = Lab::new("pkn");
        lab.seed(0.42);
        block_on(async {
            let list = crate::save_profile("Origem PKN".into(), None).await.unwrap();
            let id = profile_id(&list, "Origem PKN");
            let bytes = crate::portable::export(&id, None, None, None).unwrap();
            let preview = crate::portable::preview(&bytes).unwrap();
            assert_eq!(preview.origin, "imported");
            assert!(preview.inventory.cloud_fields >= 4);
            assert!(preview.inventory.video_fields >= 10);
            assert!(preview.inventory.categories.iter().any(|c| c == "general"));
            assert!(preview.inventory.resolution.as_ref().is_some_and(|r| r.width == 1920 && r.height == 1080));

            let imported = crate::portable::import(&bytes, "Importado PKN".into()).unwrap();
            assert_eq!(imported.portable, Some(true));
            // Muda o estado e aplica o importado (merge real).
            lab.write_ini(0.9);
            lab.set_state(|s| s.cloud = Lab::cloud_blob(0.9));
            crate::apply_profile(imported.id.clone(), Some(true)).await.unwrap();
            assert_eq!(ini_sensitivity(&lab.read_ini(Some(SUBJECT))), Some(0.42));
            assert_eq!(lab.cloud_sensitivity(), 0.42);
            assert!(crate::apply_recovery_status().unwrap().is_none());
        });
    }

    #[test]
    fn lab_integration_share_offline_payload_import_apply_roundtrip() {
        let lab = Lab::new("share-offline");
        lab.seed(0.42);
        block_on(async {
            let list = crate::save_profile("Origem Share".into(), None).await.unwrap();
            let id = profile_id(&list, "Origem Share");
            let payload = crate::share_payload(id).unwrap();
            assert!(payload.starts_with("PKN1."));
            let preview = crate::share_preview(profile_id(&list, "Origem Share")).unwrap();
            assert!(preview["settings_count"].as_u64().unwrap() >= 4);
            assert!(preview["video_count"].as_u64().unwrap() >= 10);
            assert_eq!(preview["includes_resolution"], false);

            assert!(!payload.contains(SUBJECT));
            let imported = crate::import_share_code(payload).await.unwrap();
            assert_eq!(imported.shared, Some(true));
            lab.write_ini(0.9);
            lab.set_state(|s| s.cloud = Lab::cloud_blob(0.9));
            crate::apply_profile(imported.id.clone(), Some(true)).await.unwrap();
            assert_eq!(lab.cloud_sensitivity(), 0.42);
            // Vídeo seguro compartilhado foi aplicado localmente.
            let ini = lab.read_ini(Some(SUBJECT));
            assert!(ini.contains("FrameRateLimit=144.000000"), "{ini}");
            assert!(ini.contains("bUseVSync=False"));
        });
    }

    #[test]
    fn lab_integration_share_link_generation_and_resolution_are_simulated() {
        let lab = Lab::new("share-link");
        lab.seed(0.42);
        block_on(async {
            let list = crate::save_profile("Link Sandbox".into(), None).await.unwrap();
            let id = profile_id(&list, "Link Sandbox");
            // Gera duas vezes: idempotente e sem rede.
            let code = crate::generate_share_code(id.clone()).await.unwrap();
            let again = crate::generate_share_code(id).await.unwrap();
            assert_eq!(code, again);
            assert!(code.starts_with("pkn."), "{code}");
            assert!(!code.contains("http"), "{code}");
            // Resolução simulada no sandbox (sem is.gd real).
            let imported = crate::import_share_code(code).await.unwrap();
            assert_eq!(imported.shared, Some(true));
            assert!(imported.name.starts_with("Link Sandbox"), "{}", imported.name);
            // Código inexistente falha de forma clara, sem rede.
            let missing = crate::import_share_code("pkn.XXXXX!naoexiste+".into()).await;
            assert!(missing.is_err());
        });
    }

    #[test]
    fn lab_integration_share_link_cache_file_matches_contract() {
        let lab = Lab::new("share-cache");
        lab.seed(0.42);
        block_on(async {
            let list = crate::save_profile("Cache Link".into(), None).await.unwrap();
            let id = profile_id(&list, "Cache Link");
            let payload = crate::share_payload(id.clone()).unwrap();
            let sha = {
                use sha2::{Digest, Sha256};
                format!("{:x}", Sha256::digest(payload.as_bytes()))
            };
            let dir = lab.data().join("share-codes-v2");
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join(format!("{sha}.txt")), "pkn.Cache!sandbox1+").unwrap();
            let code = crate::generate_share_code(id).await.unwrap();
            assert_eq!(code, "pkn.Cache!sandbox1+");
        });
    }

    #[test]
    fn lab_integration_shared_profile_and_imported_profile_are_distinct_origins() {
        let lab = Lab::new("origins");
        lab.seed(0.42);
        block_on(async {
            let list = crate::save_profile("Origem".into(), None).await.unwrap();
            let id = profile_id(&list, "Origem");
            assert_eq!(crate::apply_preview(id.clone()).await.unwrap()["kind"], "native");

            let payload = crate::share_payload(id).unwrap();
            let shared = crate::import_share_code(payload).await.unwrap();
            let preview = crate::apply_preview(shared.id.clone()).await.unwrap();
            assert_eq!(preview["kind"], "shared");
            assert_eq!(preview["includes_video"], false);

            // Exportar um perfil compartilhado gera um pacote com raw/share.json;
            // ao importar, a origem "shared" é preservada (não vira imported).
            let bytes = crate::portable::export(&shared.id, None, None, None).unwrap();
            let origin_preview = crate::portable::preview(&bytes).unwrap();
            assert_eq!(origin_preview.origin, "shared");
            let imported = crate::portable::import(&bytes, "De compartilhado".into()).unwrap();
            assert_eq!(imported.shared, Some(true));
            let preview = crate::apply_preview(imported.id).await.unwrap();
            assert_eq!(preview["kind"], "shared");
        });
    }
}

// ============================================================================
// Matriz de cobertura — campos cloud e vídeo (captura→share→aplicação)
// ============================================================================
mod matrix {
    use super::*;

    struct FieldSpec {
        group: String,
        game: String,
        key: String,
        min: f64,
        max: f64,
    }

    fn portable_source() -> String {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src").join("portable.rs");
        fs::read_to_string(path).expect("ler portable.rs")
    }

    fn parse_field_specs() -> Vec<FieldSpec> {
        let source = portable_source();
        let start = source.find("const FIELDS: &[Field] = &[").expect("FIELDS");
        let rest = &source[start..];
        let end = rest.find("\n];").expect("fim de FIELDS");
        let block = &rest[..end];
        let mut specs = Vec::new();
        for chunk in block.split("Field {").skip(1) {
            let capture = |name: &str| -> Option<String> {
                let needle = format!("{name}:");
                let i = chunk.find(&needle)?;
                let tail = &chunk[i + needle.len()..];
                if let Some(q) = tail.find('"') {
                    let after = &tail[q + 1..];
                    let end = after.find('"')?;
                    Some(after[..end].to_string())
                } else {
                    let num: String = tail
                        .trim_start()
                        .chars()
                        .take_while(|c| c.is_ascii_digit() || *c == '.' || *c == '-')
                        .collect();
                    Some(num.trim_end_matches('.').to_string())
                }
            };
            let Some(group) = capture("group") else { continue };
            let Some(game) = capture("game") else { continue };
            let Some(key) = capture("key") else { continue };
            let min = capture("min").and_then(|v| v.parse().ok()).unwrap_or(0.0);
            let max = capture("max").and_then(|v| v.parse().ok()).unwrap_or(1.0);
            specs.push(FieldSpec { group, game, key, min, max });
        }
        specs
    }

    fn value_for(spec: &FieldSpec) -> Value {
        match spec.group.as_str() {
            "boolSettings" => json!(true),
            "intSettings" => {
                let n = ((spec.min + spec.max) / 2.0).round().max(spec.min).min(spec.max);
                json!(n as i64)
            }
            "stringSettings" => {
                if spec.key == "color" {
                    json!("(R=255,G=128,B=0,A=255)")
                } else {
                    json!("LAB PROFILE")
                }
            }
            _ => {
                let value = if spec.max > spec.min {
                    (spec.min + spec.max) / 2.0
                } else {
                    spec.min
                };
                json!((value * 1000.0).round() / 1000.0)
            }
        }
    }

    #[test]
    fn lab_matrix_all_cloud_fields_survive_share_and_merge() {
        let specs = parse_field_specs();
        assert!(specs.len() >= 50, "esperava >=50 campos em FIELDS, encontrei {}", specs.len());
        let mut groups: std::collections::BTreeMap<String, Vec<Value>> = Default::default();
        for spec in &specs {
            groups
                .entry(spec.group.clone())
                .or_default()
                .push(json!({ "settingEnum": spec.game, "value": value_for(spec) }));
        }
        let mut cloud = serde_json::Map::new();
        for (group, entries) in &groups {
            cloud.insert(group.clone(), Value::Array(entries.clone()));
        }
        cloud.insert("actionMappings".into(), json!([]));
        let cloud = Value::Object(cloud);

        let selection = crate::portable::share_fields(&cloud).unwrap();
        assert!(
            selection.excluded.is_empty(),
            "campos descartados no share: {:?}",
            selection.excluded
        );
        assert_eq!(selection.fields.len(), specs.len());
        let share_cloud = crate::portable::share_cloud(&selection.fields).unwrap();
        let selection2 = crate::portable::share_fields(&share_cloud).unwrap();
        assert_eq!(selection.fields, selection2.fields, "share→cloud→share deve ser estável");

        // Aplicação no destino (merge_cloud) reproduz todos os campos.
        let dest = crate::portable::encode_share_cloud(&json!({
            "floatSettings": [],
            "boolSettings": [],
            "intSettings": [],
            "stringSettings": [],
            "actionMappings": []
        }))
        .unwrap();
        let encoded = crate::portable::encode_share_cloud(&share_cloud).unwrap();
        let merged = crate::portable::merge_cloud(&encoded, &dest).unwrap();
        let decoded: Value = crate::portable::decode_share_cloud(&merged).unwrap();
        let reloaded = crate::portable::share_fields(&decoded).unwrap();
        for spec in &specs {
            let key = selection
                .fields
                .keys()
                .find(|k| {
                    k.rsplit('.').next() == Some(spec.key.as_str())
                        && decoded[&spec.group]
                            .as_array()
                            .is_some_and(|a| a.iter().any(|x| x["settingEnum"] == spec.game))
                });
            assert!(key.is_some(), "campo ausente após merge: {}::{}", spec.group, spec.game);
        }
        assert_eq!(reloaded.fields.len(), specs.len());
    }

    #[test]
    fn lab_matrix_video_fields_safe_coverage_and_exclusions() {
        let ini = format!(
            "[/Script/ShooterGame.ShooterGameUserSettings]\r\n\
             ResolutionSizeX=1920\r\nResolutionSizeY=1080\r\nFrameRateLimit=144.000000\r\n\
             PreferredFullscreenMode=1\r\nFullscreenMode=1\r\nbUseVSync=True\r\n\
             [ScalabilityGroups]\r\nsg.ViewDistanceQuality=3\r\nsg.AntiAliasingQuality=3\r\n\
             sg.ShadowQuality=3\r\nsg.GlobalIlluminationQuality=3\r\nsg.ReflectionQuality=3\r\n\
             sg.PostProcessQuality=3\r\nsg.TextureQuality=3\r\nsg.EffectsQuality=3\r\n\
             sg.FoliageQuality=3\r\nsg.ShadingQuality=3\r\n"
        );
        let dir = TempDir::new("matrix-video");
        let root = dir.path().join("Config");
        let acct = root.join(SUBJECT).join("WindowsClient");
        fs::create_dir_all(&acct).unwrap();
        fs::write(acct.join("GameUserSettings.ini"), &ini).unwrap();
        let selection = crate::portable::share_video_fields(&root, None).unwrap();
        // 12 campos seguros (fps, vsync, 10 qualidades) + 4 somente leitura excluídos.
        assert_eq!(selection.fields.len(), 12, "campos: {:?}", selection.fields.keys().collect::<Vec<_>>());
        assert!(selection.fields.contains_key("display.fps_limit"));
        assert!(selection.fields.contains_key("display.vsync"));
        assert!(selection.fields.contains_key("graphics.shading"));
        for read_only in [
            "video.display.width",
            "video.display.height",
            "video.display.display_mode",
            "video.display.fullscreen_mode",
        ] {
            assert!(selection.excluded.iter().any(|x| x == read_only), "faltou exclusão {read_only}");
        }
        assert!(!selection.fields.keys().any(|k| k.contains("width") || k.contains("height")));
        crate::portable::validate_share_video(&selection.fields).unwrap();
        assert!(crate::portable::validate_share_video(
            &std::collections::BTreeMap::from([("display.fps_limit".to_string(), json!(5))])
        )
        .is_err());
    }

    #[test]
    fn lab_matrix_video_shared_apply_adds_missing_keys_in_canonical_sections() {
        // Caso real observado na máquina do proprietário (somente leitura): o
        // GameUserSettings.ini real pode não conter chaves sg.* (qualidades que
        // o jogo ainda não gravou). Aplicar um perfil compartilhado com essas
        // chaves deve acrescentá-las na seção canônica em vez de abortar.
        let dir = TempDir::new("matrix-video-append");
        let root = dir.path().join("Config");
        let acct = root.join(SUBJECT).join("WindowsClient");
        fs::create_dir_all(&acct).unwrap();
        let ini = [
            "[/Script/ShooterGame.ShooterGameUserSettings]",
            "ResolutionSizeX=1920",
            "ResolutionSizeY=1080",
            "FrameRateLimit=60.000000",
            "PreferredFullscreenMode=1",
            "bUseVSync=False",
        ]
        .join("
")
            + "
";
        fs::write(acct.join("GameUserSettings.ini"), ini).unwrap();
        let video = std::collections::BTreeMap::from([
            ("display.fps_limit".to_string(), json!(144)),
            ("display.vsync".to_string(), json!(true)),
            ("graphics.shading".to_string(), json!(2)),
            ("graphics.textures".to_string(), json!(1)),
        ]);
        crate::portable::patch_shared_local(&root, SUBJECT, &json!({}), &video).unwrap();
        let text = fs::read_to_string(acct.join("GameUserSettings.ini")).unwrap();
        assert!(text.contains("FrameRateLimit=144.000000"), "{text}");
        assert!(text.contains("bUseVSync=True"), "{text}");
        assert!(text.contains("[ScalabilityGroups]"), "{text}");
        assert!(text.contains("sg.ShadingQuality=2"), "{text}");
        assert!(text.contains("sg.TextureQuality=1"), "{text}");
        assert!(text.contains("ResolutionSizeX=1920"), "resolução do destino preservada");
        // Reaplicar os mesmos valores é idempotente.
        crate::portable::patch_shared_local(&root, SUBJECT, &json!({}), &video).unwrap();
        assert_eq!(fs::read_to_string(acct.join("GameUserSettings.ini")).unwrap(), text);
    }

    #[test]
    fn lab_matrix_video_application_in_sandbox_writes_requested_values() {
        let lab = Lab::new("video-apply");
        lab.seed(0.35);
        block_on(async {
            let list = crate::save_profile("Vídeo Origem".into(), None).await.unwrap();
            let id = profile_id(&list, "Vídeo Origem");
            // Altera os campos de vídeo seguros na origem e recaptura.
            let mut ini = lab.read_ini(Some(SUBJECT));
            ini = ini
                .replace("FrameRateLimit=144.000000", "FrameRateLimit=240.000000")
                .replace("bUseVSync=False", "bUseVSync=True")
                .replace("sg.TextureQuality=3", "sg.TextureQuality=2");
            for path in [
                lab.config().join("WindowsClient/GameUserSettings.ini"),
                lab.config().join(SUBJECT).join("WindowsClient/GameUserSettings.ini"),
            ] {
                fs::write(path, &ini).unwrap();
            }
            crate::save_profile("Vídeo Origem".into(), Some(id.clone())).await.unwrap();
            // Destino volta a valores diferentes.
            lab.write_ini(0.35);
            crate::apply_profile(id, Some(true)).await.unwrap();
            let applied = lab.read_ini(Some(SUBJECT));
            assert!(applied.contains("FrameRateLimit=240.000000"), "{applied}");
            assert!(applied.contains("bUseVSync=True"), "{applied}");
            assert!(applied.contains("sg.TextureQuality=2"), "{applied}");
            // Valor solicitado == valor gravado localmente == valor persistido em disco.
            let persisted = fs::read_to_string(
                lab.config().join(SUBJECT).join("WindowsClient/GameUserSettings.ini"),
            )
            .unwrap();
            assert_eq!(applied, persisted);
        });
    }
}

// ============================================================================
// Recuperação — cenários de interrupção/rollback via comandos reais
// ============================================================================
mod recovery {
    use super::*;

    fn setup_pending(lab: &Lab) -> (String, crate::apply_recovery::FileMap, crate::apply_recovery::FileMap) {
        lab.seed(0.35);
        let list = block_on(crate::save_profile("Rec Base".into(), None)).unwrap();
        let id = profile_id(&list, "Rec Base");
        let before_local = lab.config_map();
        let before_cloud = lab.state().cloud;

        let after_dir = lab.dir.path().join("recovery-after");
        if after_dir.exists() {
            fs::remove_dir_all(&after_dir).unwrap();
        }
        crate::profiles::copy_tree(&lab.config(), &after_dir).unwrap();
        for path in [
            after_dir.join("WindowsClient/GameUserSettings.ini"),
            after_dir.join(SUBJECT).join("WindowsClient/GameUserSettings.ini"),
        ] {
            fs::write(path, Lab::ini_text(0.9)).unwrap();
        }
        let after_local = crate::profiles::file_map(&after_dir).unwrap();
        let after_cloud = Lab::cloud_blob(0.9);
        let session = block_on(crate::riot::session()).unwrap();
        crate::apply_recovery::begin(
            &session,
            &before_cloud,
            &after_cloud,
            &before_local,
            &after_local,
            "Config-stage-rec",
            "Config-old-rec",
        )
        .unwrap();
        (id, before_local, after_local)
    }

    #[allow(dead_code)]
    fn replace_config(lab: &Lab, source: &Path) {
        let config = lab.config();
        let parent = config.parent().unwrap();
        let saved = parent.join("Config-current-save");
        if saved.exists() {
            fs::remove_dir_all(&saved).unwrap();
        }
        fs::rename(&config, &saved).unwrap();
        crate::profiles::copy_tree(source, &config).unwrap();
        fs::remove_dir_all(&saved).unwrap();
    }

    #[test]
    fn lab_recovery_keep_current_with_cloud_after_rolls_back_cloud_and_keeps_local() {
        let lab = Lab::new("keep-current");
        let (_id, before_local, _after_local) = setup_pending(&lab);
        // Estado típico: nuvem já recebeu o perfil, Config local ficou em "before".
        lab.set_state(|s| s.cloud = Lab::cloud_blob(0.9));
        block_on(async {
            let status = crate::apply_recovery_status().unwrap();
            match &status {
                crate::apply_recovery::RecoveryStatus::Pending { classification, .. } => {
                    assert_eq!(classification, "before");
                }
                other => panic!("esperava Pending: {}", status_text(&other)),
            }
            let retried = crate::retry_apply_recovery().await.unwrap();
            match &retried {
                crate::apply_recovery::RecoveryStatus::Pending { can_keep_current, .. } => {
                    assert!(*can_keep_current, "manter atuais deve ser oferecido");
                }
                other => panic!("esperava Pending: {}", status_text(&other)),
            }
            let resolved = crate::resolve_apply_recovery("keep_current".into()).await.unwrap();
            assert!(resolved.is_none());
            // Config local continua exatamente "before"; nuvem volta a "before".
            assert_eq!(lab.config_map(), before_local);
            assert_eq!(lab.cloud_sensitivity(), 0.35);
        });
    }

    #[test]
    fn lab_recovery_keep_current_refuses_incoherent_states() {
        let lab = Lab::new("keep-refuse");
        setup_pending(&lab);
        // local=before, nuvem inesperada → não pode "manter" sem coerência.
        lab.set_state(|s| s.cloud = Lab::cloud_blob(0.55));
        block_on(async {
            let error = match crate::resolve_apply_recovery("keep_current".into()).await {
                Err(e) => e,
                Ok(status) => panic!("keep_current deveria recusar: {}", status_text(&status)),
            };
            assert!(!error.is_empty());
            assert!(crate::apply_recovery_status().unwrap().is_pending());
        });
    }

    #[test]
    fn lab_recovery_ambiguous_config_can_be_quarantined_preserving_evidence() {
        let lab = Lab::new("ambiguous");
        setup_pending(&lab);
        // Config diverge de before e after (ex.: jogo escreveu por cima).
        fs::write(
            lab.config().join(SUBJECT).join("WindowsClient/GameUserSettings.ini"),
            Lab::ini_text(0.11),
        )
        .unwrap();
        let divergent = lab.config_map();
        block_on(async {
            let status = crate::apply_recovery_status().unwrap();
            match &status {
                crate::apply_recovery::RecoveryStatus::Pending {
                    classification,
                    can_complete_after,
                    can_restore_before,
                    can_keep_current,
                    can_quarantine,
                    ..
                } => {
                    assert_eq!(classification, "ambiguous");
                    assert!(!can_complete_after && !can_keep_current);
                    // Quarentena é recusada com Config divergente (exigiria
                    // abandonar o estado atual sem recuperação segura).
                    assert!(*can_restore_before && !*can_quarantine);
                }
                other => panic!("esperava Pending ambíguo: {}", status_text(&other)),
            }
            // Concluir/manter recusam; restaurar antes restaura e PRESERVA o divergente.
            assert!(crate::resolve_apply_recovery("complete_after".into()).await.is_err());
            assert!(crate::resolve_apply_recovery("keep_current".into()).await.is_err());
            crate::resolve_apply_recovery("restore_before".into()).await.unwrap();
            assert!(crate::apply_recovery_status().unwrap().is_none());
            assert_eq!(ini_sensitivity(&lab.read_ini(Some(SUBJECT))), Some(0.35));
            let preserved = fs::read_dir(lab.config().parent().unwrap())
                .unwrap()
                .filter_map(|e| e.ok())
                .map(|e| e.path())
                .find(|p| {
                    p.file_name()
                        .map(|n| n.to_string_lossy().starts_with("Config-preserved-"))
                        .unwrap_or(false)
                })
                .expect("estado divergente preservado");
            assert_eq!(crate::profiles::file_map(&preserved).unwrap(), divergent);
        });
    }

    #[test]
    fn lab_recovery_invalid_journal_can_be_quarantined_without_deleting_data() {
        let lab = Lab::new("invalid-journal");
        lab.seed(0.35);
        let pending = lab.locks().join("apply-pending");
        fs::create_dir_all(&pending).unwrap();
        fs::write(pending.join("record.json"), b"{ isto nao e json").unwrap();
        let config_before = lab.config_map();
        block_on(async {
            let status = crate::apply_recovery_status().unwrap();
            assert!(matches!(status, crate::apply_recovery::RecoveryStatus::Invalid { .. }), "{}", status_text(&status));
            let after = crate::resolve_apply_recovery("quarantine".into()).await.unwrap();
            assert!(after.is_none());
            assert_eq!(lab.config_map(), config_before, "quarentena nunca toca no Config");
            let quarantined = fs::read_dir(lab.locks())
                .unwrap()
                .filter_map(|e| e.ok())
                .any(|e| e.file_name().to_string_lossy().starts_with("apply-quarantined-"));
            assert!(quarantined, "evidência preservada em quarentena");
        });
    }

    #[test]
    fn lab_recovery_account_mismatch_blocks_actions() {
        let lab = Lab::new("account-mismatch");
        setup_pending(&lab);
        lab.set_state(|s| s.subject = OTHER_SUBJECT.into());
        block_on(async {
            let retried = crate::retry_apply_recovery().await.unwrap();
            match retried {
                crate::apply_recovery::RecoveryStatus::Pending { blocked, .. } => {
                    assert_eq!(blocked.as_deref(), Some("account_mismatch"));
                }
                other => panic!("esperava blocked account_mismatch: {}", status_text(&other)),
            }
            assert!(crate::resolve_apply_recovery("restore_before".into()).await.is_err());
        });
    }

    #[test]
    fn lab_recovery_complete_after_completes_local_from_stage() {
        let lab = Lab::new("complete-after");
        setup_pending(&lab);
        // Simula crash entre os dois renames: Config ausente, stage com o estado
        // posterior presente no diretório nomeado, nuvem == after.
        let parent = lab.config().parent().unwrap().to_path_buf();
        let after_dir = lab.dir.path().join("recovery-after");
        fs::rename(&after_dir, parent.join("Config-stage-rec")).unwrap();
        fs::rename(&lab.config(), parent.join("Config-temp-away")).unwrap();
        lab.set_state(|s| s.cloud = Lab::cloud_blob(0.9));
        block_on(async {
            let status = crate::apply_recovery_status().unwrap();
            match &status {
                crate::apply_recovery::RecoveryStatus::Pending {
                    can_complete_after,
                    can_restore_before,
                    ..
                } => {
                    assert!(*can_complete_after && *can_restore_before, "{}", status_text(&status));
                }
                other => panic!("esperava Pending recuperável: {}", status_text(&other)),
            }
            crate::resolve_apply_recovery("complete_after".into()).await.unwrap();
            assert!(crate::apply_recovery_status().unwrap().is_none());
            assert_eq!(ini_sensitivity(&lab.read_ini(Some(SUBJECT))), Some(0.9));
            assert_eq!(lab.cloud_sensitivity(), 0.9);
        });
        let _ = fs::remove_dir_all(parent.join("Config-temp-away"));
    }
}

trait StatusExt {
    fn is_none(&self) -> bool;
    fn is_pending(&self) -> bool;
}
impl StatusExt for crate::apply_recovery::RecoveryStatus {
    fn is_none(&self) -> bool {
        matches!(self, crate::apply_recovery::RecoveryStatus::None)
    }
    fn is_pending(&self) -> bool {
        matches!(self, crate::apply_recovery::RecoveryStatus::Pending { .. })
    }
}

fn status_text(status: &crate::apply_recovery::RecoveryStatus) -> String {
    use crate::apply_recovery::RecoveryStatus::*;
    match status {
        None => "none".into(),
        Invalid {
            detail,
            can_quarantine,
        } => format!("invalid(quarantine={can_quarantine}): {detail}"),
        Pending {
            classification,
            can_restore_before,
            can_complete_after,
            can_keep_current,
            can_quarantine,
            blocked,
            ..
        } => format!(
            "pending({classification}, restore={can_restore_before}, complete={can_complete_after}, keep={can_keep_current}, quarantine={can_quarantine}, blocked={blocked:?})"
        ),
    }
}

// ============================================================================
// Ambientes — separação Sandbox/Live/Produção (sem tocar dados reais)
// ============================================================================
mod env {
    use super::*;

    struct EnvRestore(Vec<(&'static str, Option<OsString>)>);
    impl Drop for EnvRestore {
        fn drop(&mut self) {
            for (key, value) in self.0.drain(..) {
                match value {
                    Some(v) => std::env::set_var(key, v),
                    None => std::env::remove_var(key),
                }
            }
        }
    }

    #[test]
    fn lab_env_dev_live_uses_real_config_and_shared_locks_without_touching_data() {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let saved: Vec<(&'static str, Option<OsString>)> =
            ENV_KEYS.iter().map(|k| (*k, std::env::var_os(k))).collect();
        let _restore = EnvRestore(saved);
        for key in ENV_KEYS {
            std::env::remove_var(key);
        }
        let tmp = TempDir::new("lab-env");
        let missing = tmp.path().join("nao-usar");
        // Overrides de Sandbox precisam ser ignorados no Dev Live.
        std::env::set_var("PONKAN_CONFIG_ROOT", &missing);
        std::env::set_var("PONKAN_DATA_ROOT", &missing);
        std::env::set_var("PONKAN_ENV", "live");

        let env = crate::dev_env::current();
        assert_eq!(env, crate::dev_env::Environment::Live);
        assert_eq!(crate::dev_env::name(), "live");
        let base = PathBuf::from(std::env::var("LOCALAPPDATA").unwrap());
        assert_eq!(
            crate::profiles::data_root().unwrap(),
            base.join("PonkanDevData"),
            "Dev Live mantém os dados próprios do app separados da versão publicada"
        );
        assert_eq!(
            crate::profiles::config_root().unwrap(),
            base.join("VALORANT").join("Saved").join("Config"),
            "Dev Live usa a configuração real (ignora override de sandbox)"
        );
        assert_eq!(
            crate::storage_lock::locks_root().unwrap(),
            base.join("PonkanLocks"),
            "Dev Live compartilha o lock de operação com a versão publicada"
        );
        // A semeadura de fixtures do sandbox não age no Dev Live (não cria nada).
        crate::dev_fixtures::ensure_sandbox().unwrap();
        assert!(!missing.exists());

        // De volta ao sandbox: raiz própria separada do Dev Live; override honrado.
        std::env::remove_var("PONKAN_ENV");
        assert_eq!(crate::dev_env::current(), crate::dev_env::Environment::Sandbox);
        assert_eq!(crate::profiles::data_root().unwrap(), missing);
        assert_eq!(
            crate::storage_lock::locks_root().unwrap(),
            missing.join("locks")
        );
        std::env::remove_var("PONKAN_DATA_ROOT");
        std::env::remove_var("PONKAN_CONFIG_ROOT");
        assert_eq!(
            crate::profiles::data_root().unwrap(),
            base.join("PonkanDevData").join("sandbox-data"),
            "Dev Sandbox usa biblioteca própria, separada do Dev Live"
        );
        assert_eq!(
            crate::storage_lock::locks_root().unwrap(),
            base.join("PonkanDevData").join("sandbox-data").join("locks")
        );
        assert_eq!(
            crate::profiles::config_root().unwrap(),
            base.join("PonkanDevData").join("sandbox-data").join("sandbox").join("Config")
        );
    }
}

// ============================================================================
// Validação real externa (nível 2, SOMENTE LEITURA, exige --allow-real)
// ============================================================================
mod real_external {
    use super::*;

    #[test]
    #[ignore = "leitura real externa: exige --allow-real / PONKAN_LAB_REAL=1"]
    fn lab_real_external_local_config_readonly_coverage() {
        assert_eq!(std::env::var("PONKAN_LAB_REAL").as_deref(), Ok("1"));
        let base = match std::env::var("LOCALAPPDATA") {
            Ok(v) => PathBuf::from(v),
            Err(_) => {
                println!("LAB_NOTE: NÃO APLICÁVEL — LOCALAPPDATA ausente.");
                return;
            }
        };
        let config = base.join("VALORANT").join("Saved").join("Config");
        if !config.is_dir() {
            println!("LAB_NOTE: NÃO APLICÁVEL — configuração local do VALORANT ausente nesta máquina.");
            return;
        }
        // Somente leitura: nenhum valor privado é impresso; apenas contagens e
        // campos portáveis reconhecidos.
        let mut accounts = 0usize;
        let mut ini_files = 0usize;
        for entry in fs::read_dir(&config).into_iter().flatten().flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if name.len() >= 36 && name.as_bytes().get(36).is_none_or(|b| *b == b'-') {
                accounts += 1;
            }
            let ini = path.join("WindowsClient").join("GameUserSettings.ini");
            if ini.is_file() {
                ini_files += 1;
            }
        }
        let video = crate::portable::share_video_fields(&config, None)
            .map(|s| format!("{} campos seguros, {} excluídos", s.fields.len(), s.excluded.len()))
            .unwrap_or_else(|e| format!("indisponível ({e})"));
        let installed = crate::portable::installed_video_preview(&config);
        println!(
            "LAB_NOTE: Config real observada (somente leitura): contas={accounts}, GameUserSettings={ini_files}, vídeo portável: {video}, possui vídeo: {}, resolução detectada: {}",
            installed.0,
            if installed.1.is_some() { "sim" } else { "não" }
        );
        println!(
            "LAB_NOTE: PENDENTE (nível 2/nuvem e nível 3/jogo): captura/aplicação reais e confirmação dentro do VALORANT não executadas — exigem autorização explícita."
        );
    }

    #[test]
    #[ignore = "leitura real externa: exige --allow-real / PONKAN_LAB_REAL=1"]
    fn lab_real_external_display_capabilities_readonly() {
        assert_eq!(std::env::var("PONKAN_LAB_REAL").as_deref(), Ok("1"));
        #[cfg(windows)]
        {
            use windows_sys::Win32::Graphics::Gdi::{
                EnumDisplaySettingsW, DEVMODEW, ENUM_CURRENT_SETTINGS,
            };
            let mut mode: DEVMODEW = unsafe { std::mem::zeroed() };
            mode.dmSize = std::mem::size_of::<DEVMODEW>() as u16;
            let current_ok = unsafe { EnumDisplaySettingsW(std::ptr::null(), ENUM_CURRENT_SETTINGS, &mut mode) };
            if current_ok == 0 {
                println!("LAB_NOTE: NÃO APLICÁVEL — EnumDisplaySettings indisponível (sessão sem display).");
                return;
            }
            let w = mode.dmPelsWidth;
            let h = mode.dmPelsHeight;
            let hz = mode.dmDisplayFrequency;
            // Verifica suporte a 1920x1080 (sem alterar o modo atual).
            let mut mode_index = 0u32;
            let mut supports_1080 = false;
            loop {
                let mut candidate: DEVMODEW = unsafe { std::mem::zeroed() };
                candidate.dmSize = std::mem::size_of::<DEVMODEW>() as u16;
                let ok = unsafe { EnumDisplaySettingsW(std::ptr::null(), mode_index, &mut candidate) };
                if ok == 0 {
                    break;
                }
                if candidate.dmPelsWidth == 1920 && candidate.dmPelsHeight == 1080 {
                    supports_1080 = true;
                    break;
                }
                mode_index += 1;
                if mode_index > 1000 {
                    break;
                }
            }
            println!(
                "LAB_NOTE: Display primário (somente leitura): modo atual disponível, {}Hz, suporte 1920x1080={supports_1080}.",
                hz
            );
            let _ = (w, h);
        }
        #[cfg(not(windows))]
        {
            println!("LAB_NOTE: NÃO APLICÁVEL — capacidades de display somente implementadas no Windows.");
        }
    }
}
