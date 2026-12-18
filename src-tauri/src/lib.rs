mod apply_flow;
mod apply_recovery;
mod desktop;
#[cfg_attr(not(debug_assertions), allow(dead_code))]
mod dev_env;
mod migration;
mod portable;
mod portable_local;
mod profiles;
mod riot;
mod share;
mod storage_lock;
mod store;
mod trash;

#[cfg(debug_assertions)]
mod dev_fixtures;
#[cfg(debug_assertions)]
mod sandbox_riot;
#[cfg(all(test, debug_assertions))]
mod lab;
#[cfg(all(test, debug_assertions))]
mod lab_real_write;
#[cfg(all(test, debug_assertions))]
mod lab_compat;
#[cfg(test)]
mod testutil;
use tauri_plugin_clipboard_manager::ClipboardExt;
#[cfg(all(windows, debug_assertions))]
use tauri_plugin_deep_link::DeepLinkExt;

use profiles::Profile;
use tauri::Manager;

#[tauri::command]
fn list_profiles() -> Result<Vec<Profile>, String> {
    profiles::list()
}

/// Ambiente ativo ("production" | "sandbox" | "live"). Na build pública é
/// sempre "production"; em builds de desenvolvimento identifica claramente o
/// Dev Sandbox ou o Dev Live na interface.
#[cfg(debug_assertions)]
#[tauri::command]
fn dev_environment() -> String {
    dev_env::name().to_string()
}

#[tauri::command]
async fn save_profile(name: String, id: Option<String>) -> Result<Vec<Profile>, String> {
    let _operation = desktop::operation()?;
    let _game_lock = storage_lock::acquire_game()?;
    apply_recovery::reconcile_pending().await?;
    let session = riot::session().await?;
    let cloud = riot::read_for(&session).await?;
    riot::assert_current_session(&session).await?;
    profiles::save(name, id, cloud, &session).await
}

struct NativeApply<'a> {
    plan: portable_local::Plan,
    session: &'a riot::Session,
}
impl apply_flow::Backend for NativeApply<'_> {
    fn emergency_backup(&self, before: &str) -> Result<(), String> {
        profiles::emergency_backup(before, self.session.subject.as_deref()).map(|_| ())
    }
    fn game_closed(&self) -> Result<(), String> {
        profiles::require_game_closed()
    }
    async fn assert_session(&self) -> Result<(), String> {
        riot::assert_current_session(self.session).await
    }
    async fn read_cloud(&self) -> Result<String, String> {
        riot::read_for(self.session).await
    }
    fn cloud_equals(&self, left: &str, right: &str) -> bool {
        riot::cloud_equals(left, right)
    }
    fn verify_before(&self) -> Result<(), String> {
        self.plan.verify_before()
    }
    fn begin(&self, before: &str, intended: &str) -> Result<(), String> {
        let (local_before, local_after) = self.plan.maps();
        let (stage_dir, original_dir) = self.plan.dir_names();
        apply_recovery::begin(
            self.session,
            before,
            intended,
            local_before,
            local_after,
            &stage_dir,
            &original_dir,
        )
    }
    async fn write_cloud(&self, data: &str) -> Result<(), String> {
        riot::write_for(self.session, data).await
    }
    async fn rollback_cloud(&self, before: &str, intended: &str) -> Result<(), String> {
        riot::rollback_for(self.session, before, intended).await
    }
    fn commit(&self) -> Result<(), String> {
        self.plan.commit()
    }
    fn verify_after(&self) -> Result<(), String> {
        self.plan.verify_after()
    }
    async fn reconcile(&self) -> Result<(), String> {
        apply_recovery::reconcile(self.session, false).await
    }
    fn finish(&self) {
        self.plan.finish();
    }
}
async fn apply_transaction(
    plan: portable_local::Plan,
    session: &riot::Session,
    before: &str,
    intended: &str,
    auto_backup: bool,
) -> Result<(), String> {
    apply_flow::run(
        &NativeApply { plan, session },
        before,
        intended,
        auto_backup,
    )
    .await
}

/// Nuvem coerente com o plano local nativo: restauração integral (mesma conta)
/// usa a nuvem do perfil; transferência portátil (outra conta ou origem
/// desconhecida) mescla apenas campos portáteis, preservando os dados
/// exclusivos da conta de destino.
fn native_cloud_target(
    plan: &portable_local::Plan,
    selected: String,
    previous: &str,
) -> Result<String, String> {
    if plan.full_restore() {
        Ok(selected)
    } else {
        portable::merge_cloud(&selected, previous)
    }
}

#[tauri::command]
async fn apply_profile(id: String, auto_backup: Option<bool>) -> Result<(), String> {
    let _operation = desktop::operation()?;
    let _game_lock = storage_lock::acquire_game()?;
    profiles::require_game_closed()?;
    apply_recovery::reconcile_pending().await?;
    let session = riot::session().await?;
    let previous = riot::read_for(&session).await?;
    let subject = session
        .subject
        .as_deref()
        .ok_or("Identidade Riot indisponível")?;
    let target = profiles::config_root()?;
    let (plan, selected) = if profiles::find(&id)?.shared == Some(true) {
        let share = share::load(&id)?;
        let cloud = portable::share_cloud(&share.settings)?;
        let merged = if share.settings.is_empty() {
            previous.clone()
        } else {
            portable::merge_cloud(&portable::encode_share_cloud(&cloud)?, &previous)?
        };
        (
            portable_local::Plan::prepare_shared(&target, subject, &cloud, &share.video)?,
            merged,
        )
    } else {
        let profile = profiles::find(&id)?;
        let selected = profiles::cloud_for(&id)?;
        let source = profiles::config_for(&id)?;
        if portable::is_imported(&id)? {
            (
                portable_local::Plan::prepare(&source, &target, subject)?,
                portable::merge_cloud(&selected, &previous)?,
            )
        } else {
            let plan = portable_local::Plan::prepare_native(
                &source,
                &target,
                subject,
                profile.source_subject.as_deref(),
            )?;
            let cloud = native_cloud_target(&plan, selected, &previous)?;
            (plan, cloud)
        }
    };
    apply_transaction(
        plan,
        &session,
        &previous,
        &selected,
        auto_backup.unwrap_or(true),
    )
    .await
}

#[derive(serde::Serialize)]
struct ProfileMatch {
    id: String,
    state: String,
    reason: Option<String>,
}

#[tauri::command]
async fn matching_profiles() -> Result<Vec<ProfileMatch>, String> {
    let local = profiles::config_root()?;
    // Sem sessão/jogo a verificação fica "unavailable" — o indicador não some (F12).
    let cloud = match riot::session().await {
        Ok(session) => riot::read_for(&session)
            .await
            .ok()
            .map(|c| (c, session.subject)),
        Err(_) => None,
    };
    let mut out = Vec::new();
    for p in profiles::list()? {
        if p.portable == Some(true) {
            continue;
        }
        let (saved, config) = match (profiles::cloud_for(&p.id), profiles::config_for(&p.id)) {
            (Ok(sv), Ok(cf)) => (sv, cf),
            _ => {
                out.push(ProfileMatch {
                    id: p.id,
                    state: "unknown".into(),
                    reason: Some("Não foi possível ler este perfil.".into()),
                });
                continue;
            }
        };
        let Some((live, subject)) = &cloud else {
            out.push(ProfileMatch {
                id: p.id,
                state: "unavailable".into(),
                reason: Some("Verificação indisponível. Abra o VALORANT nesta conta para comparar.".into()),
            });
            continue;
        };
        let subject = subject.as_deref().unwrap_or("");
        let cloud_eq = riot::cloud_equals(live, &saved);
        let local_eq = profiles::relevant_local_equal(
            &config,
            &local,
            p.source_subject.as_deref(),
            subject,
        )
        .unwrap_or(false);
        let (state, reason) = if cloud_eq && local_eq {
            ("match", None)
        } else if cloud_eq {
            ("partial", Some("A nuvem corresponde ao perfil, mas os arquivos locais divergem.".into()))
        } else {
            ("divergent", Some("As configurações atuais diferem deste perfil.".into()))
        };
        out.push(ProfileMatch { id: p.id, state: state.into(), reason });
    }
    Ok(out)
}

#[tauri::command]
fn rename_profile(id: String, name: String) -> Result<Vec<Profile>, String> {
    let _operation = desktop::operation()?;
    profiles::rename(&id, name)
}

#[tauri::command]
fn delete_profile(
    id: String,
    avatar: Option<String>,
    favorite: Option<bool>,
) -> Result<trash::Entry, String> {
    let _operation = desktop::operation()?;
    trash::delete(&id, avatar, favorite.unwrap_or(false))
}
#[tauri::command]
fn list_trash() -> Result<Vec<trash::Entry>, String> {
    trash::list()
}
#[tauri::command]
fn restore_trash(id: String) -> Result<trash::Entry, String> {
    let _operation = desktop::operation()?;
    trash::restore(&id)
}
#[tauri::command]
fn purge_trash(id: String) -> Result<(), String> {
    let _operation = desktop::operation()?;
    trash::purge(&id)
}

#[tauri::command]
async fn generate_share_code(id: String) -> Result<String, String> {
    let _operation = desktop::operation()?;
    share::short::generate(&id).await
}
#[tauri::command]
fn share_payload(id: String) -> Result<String, String> {
    let _operation = desktop::operation()?;
    share::make(&id)
}
/// Abre o repositório oficial no navegador padrão. O destino é fixo e
/// validado aqui; o frontend nunca fornece uma URL arbitrária.
#[tauri::command]
fn open_github() -> Result<(), String> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        let verb: Vec<u16> = "open".encode_utf16().chain(Some(0)).collect();
        let url: Vec<u16> = "https://github.com/rfpupo/ponkan"
            .encode_utf16()
            .chain(Some(0))
            .collect();
        let result = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                verb.as_ptr(),
                url.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            )
        };
        if result as isize <= 32 {
            return Err("Não foi possível abrir o navegador".into());
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        Err("Abertura de links externos não é suportada nesta plataforma".into())
    }
}
#[tauri::command]
fn clipboard_read_text(app: tauri::AppHandle) -> Result<String, String> {
    let text = app
        .clipboard()
        .read_text()
        .map_err(|_| "Não foi possível ler a área de transferência.".to_string())?;
    if text.len() > 1024 * 1024 {
        return Err("Texto grande demais para ler.".into());
    }
    Ok(text)
}
#[tauri::command]
fn clipboard_write_text(app: tauri::AppHandle, text: String) -> Result<(), String> {
    if text.len() > 1024 * 1024 {
        return Err("Texto grande demais para copiar.".into());
    }
    app.clipboard()
        .write_text(text)
        .map_err(|_| "Não foi possível copiar o texto.".into())
}
#[tauri::command]
async fn import_share_code(input: String) -> Result<Profile, String> {
    let _operation = desktop::operation()?;
    share::short::import(&input).await
}
#[tauri::command]
fn has_pending_share(queue: tauri::State<'_, share::Queue>) -> Result<bool, String> {
    queue.has_pending()
}
#[tauri::command]
fn import_next_share(queue: tauri::State<'_, share::Queue>) -> Result<Option<Profile>, String> {
    let _operation = desktop::operation()?;
    queue.pop()?.map(|uri| share::import_uri(&uri)).transpose()
}

#[tauri::command]
async fn export_pkn(
    id: String,
    avatar: Option<String>,
    author: Option<String>,
    description: Option<String>,
) -> Result<bool, String> {
    let _operation = desktop::operation()?;
    tauri::async_runtime::spawn_blocking(move || {
        let profile = profiles::find(&id)?;
        let name = profile.name;
        let bytes = portable::export(&id, avatar, author, description)?;
        portable::choose_export(&name, &bytes)
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn select_pkn(
    state: tauri::State<'_, PendingImport>,
) -> Result<Option<portable::Preview>, String> {
    let _operation = desktop::operation()?;
    let chosen = tauri::async_runtime::spawn_blocking(portable::choose_import)
        .await
        .map_err(|e| e.to_string())??;
    let mut pending = state.0.lock().map_err(|_| "Importação indisponível")?;
    *pending = None;
    let Some(bytes) = chosen else { return Ok(None) };
    let preview = portable::preview(&bytes)?;
    *pending = Some(bytes);
    Ok(Some(preview))
}
#[tauri::command]
fn import_pkn(name: String, state: tauri::State<'_, PendingImport>) -> Result<Profile, String> {
    let _operation = desktop::operation()?;
    let mut pending = state.0.lock().map_err(|_| "Importação indisponível")?;
    let bytes = pending.as_ref().ok_or("Selecione um arquivo .pkn")?;
    let p = portable::import(bytes, name)?;
    *pending = None;
    Ok(p)
}
#[tauri::command]
fn cancel_pkn(state: tauri::State<'_, PendingImport>) -> Result<(), String> {
    *state.0.lock().map_err(|_| "Importação indisponível")? = None;
    Ok(())
}
#[tauri::command]
fn desktop_preferences(app: tauri::AppHandle) -> Result<desktop::DesktopState, String> {
    desktop::get(&app)
}
#[tauri::command]
fn update_desktop_preference(
    app: tauri::AppHandle,
    key: String,
    value: serde_json::Value,
) -> Result<desktop::DesktopState, String> {
    desktop::update(&app, &key, value)
}
#[tauri::command]
fn apply_recovery_status() -> Result<apply_recovery::RecoveryStatus, String> {
    apply_recovery::status()
}
#[tauri::command]
async fn retry_apply_recovery() -> Result<apply_recovery::RecoveryStatus, String> {
    let _operation = desktop::operation()?;
    apply_recovery::retry().await
}
#[tauri::command]
async fn resolve_apply_recovery(action: String) -> Result<apply_recovery::RecoveryStatus, String> {
    let _operation = desktop::operation()?;
    let _game_lock = storage_lock::acquire_game()?;
    apply_recovery::resolve(&action).await?;
    apply_recovery::status()
}
#[tauri::command]
async fn apply_preview(id: String) -> Result<serde_json::Value, String> {
    let p = profiles::find(&id)?;
    let kind = if p.shared == Some(true) {
        "shared"
    } else if p.portable == Some(true) {
        "imported"
    } else {
        "native"
    };
    let mut warnings: Vec<String> = Vec::new();
    let mut cross_account = false;
    let mut full_restore = false;
    if kind == "native" {
        let current = riot::session().await.ok().and_then(|s| s.subject);
        let root = profiles::config_for(&id).ok();
        match (p.source_subject.as_deref(), current.as_deref()) {
            (Some(src), Some(cur)) if src != cur => {
                cross_account = true;
                full_restore = false;
                warnings.push("Perfil de outra conta: as configurações são transferidas sem substituir os arquivos de outras contas.".into());
            }
            (_, Some(cur)) => {
                full_restore = root.as_deref().is_some_and(|root| {
                    portable_local::native_full_restore(root, cur, p.source_subject.as_deref())
                });
                if p.source_subject.is_none() {
                    if full_restore {
                        warnings.push("Perfil nativo legado sem conta de origem registrada; a restauração é escopada à conta atual.".into());
                    } else {
                        warnings.push("Perfil nativo legado sem conta de origem registrada; as configurações são transferidas de forma mesclada, sem substituir os arquivos de outras contas.".into());
                    }
                } else if !full_restore {
                    warnings.push("Perfil de outra conta: as configurações são transferidas sem substituir os arquivos de outras contas.".into());
                }
            }
            (Some(_), None) => warnings.push("Não foi possível confirmar a conta atual. Abra o VALORANT nesta conta para uma restauração integral.".into()),
            (None, None) => warnings.push("Perfil nativo legado sem conta de origem registrada; a restauração é escopada à conta atual.".into()),
        }
    } else if kind == "shared" {
        warnings.push("Perfil recebido por código: resolução, modo de tela e monitor não são transferidos.".into());
    }
    let (includes_video, resolution) = match profiles::config_for(&id) {
        Ok(root) => portable::installed_video_preview(&root),
        Err(_) => (false, None),
    };
    Ok(serde_json::json!({
        "kind": kind,
        "cross_account": cross_account,
        "full_restore": full_restore,
        "includes_video": includes_video,
        "resolution": resolution,
        "warnings": warnings,
    }))
}
#[tauri::command]
fn share_preview(id: String) -> Result<serde_json::Value, String> {
    let profile = profiles::find(&id)?;
    let (settings_count, video_count, dropped) = if profile.shared == Some(true) {
        let share = share::load(&id)?;
        (share.settings.len(), share.video.len(), Vec::new())
    } else {
        let cloud = portable::decode_share_cloud(&profiles::cloud_for(&id)?)?;
        let settings = portable::share_fields(&cloud)?;
        let video = portable::share_video_fields(
            &profiles::config_for(&id)?,
            profile.source_subject.as_deref(),
        )?;
        (
            settings.fields.len(),
            video.fields.len(),
            [settings.excluded, video.excluded].concat(),
        )
    };
    let mut excluded = portable::share_excluded_labels();
    for item in dropped {
        if !excluded.contains(&item) {
            excluded.push(item);
        }
    }
    Ok(serde_json::json!({
        "settings_count": settings_count,
        "video_count": video_count,
        "excluded": excluded,
        "includes_resolution": false,
    }))
}
#[tauri::command]
fn save_recovery_status() -> Result<serde_json::Value, String> {
    profiles::save_recovery_status()
}
#[tauri::command]
fn recover_save_profiles() -> Result<serde_json::Value, String> {
    let _operation = desktop::operation()?;
    profiles::recover_saves()?;
    profiles::save_recovery_status()
}
#[derive(Default)]
struct PendingImport(std::sync::Mutex<Option<Vec<u8>>>);
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(not(debug_assertions))]
    if let Err(error) = migration::ensure_release_ready() {
        rfd::MessageDialog::new()
            .set_title("Ponkan")
            .set_description(error)
            .set_level(rfd::MessageLevel::Error)
            .show();
        return;
    }
    let queue = share::Queue::default();
    queue.push_args(std::env::args().skip(1));
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            let startup = args.iter().any(|a| a == "--autostart");
            if app
                .state::<share::Queue>()
                .push_args(args.into_iter().skip(1))
                || !startup
            {
                desktop::show(app);
            }
        }))
        .plugin(
            tauri_plugin_autostart::Builder::new()
                .app_name(if cfg!(debug_assertions) {
                    "ponkan-dev"
                } else {
                    "ponkan"
                })
                .args(["--autostart"])
                .build(),
        )
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .manage(queue)
        .manage(PendingImport::default())
        .on_window_event(desktop::on_window_event)
        .setup(move |app| {
            #[cfg(debug_assertions)]
            if let Err(error) = dev_fixtures::ensure_sandbox() {
                eprintln!("Sandbox de desenvolvimento indisponível: {error}");
            }
            #[cfg(all(windows, debug_assertions))]
            app.deep_link().register(share::scheme())?;

            if let (Some(window), Some(icon)) =
                (app.get_webview_window("main"), app.default_window_icon())
            {
                window.set_icon(icon.clone())?;
            }
            #[cfg(target_os = "windows")]
            if let Some(window) = app.get_webview_window("main") {
                if let Ok(hwnd) = window.hwnd() {
                    // Windows 11: request the native, small rounded corners.
                    #[link(name = "dwmapi")]
                    extern "system" {
                        fn DwmSetWindowAttribute(
                            hwnd: *mut std::ffi::c_void,
                            attribute: u32,
                            value: *const std::ffi::c_void,
                            size: u32,
                        ) -> i32;
                    }
                    let preference: u32 = 3;
                    unsafe {
                        let _ = DwmSetWindowAttribute(
                            hwnd.0 as _,
                            33,
                            (&preference as *const u32).cast(),
                            4,
                        );
                    }
                }
            }
            desktop::setup(app).map_err(std::io::Error::other)?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_profiles,
            #[cfg(debug_assertions)]
            dev_environment,
            generate_share_code,
            share_payload,
            open_github,
            clipboard_read_text,
            clipboard_write_text,
            import_share_code,
            has_pending_share,
            import_next_share,
            matching_profiles,
            apply_preview,
            share_preview,
            save_profile,
            apply_profile,
            rename_profile,
            delete_profile,
            list_trash,
            restore_trash,
            purge_trash,
            desktop_preferences,
            update_desktop_preference,
            export_pkn,
            select_pkn,
            import_pkn,
            cancel_pkn,
            apply_recovery_status,
            resolve_apply_recovery,
            retry_apply_recovery,
            save_recovery_status,
            recover_save_profiles,
            store::store_snapshot,
        ])
        .run(tauri::generate_context!())
        .expect("failed to start Ponkan");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TempDir;
    use serde_json::json;

    fn account(root: &std::path::Path, subject: &str, sensitivity: &str) {
        let dir = root.join(format!("{subject}-ap"));
        std::fs::create_dir_all(dir.join("WindowsClient")).unwrap();
        std::fs::write(
            dir.join("WindowsClient/GameUserSettings.ini"),
            format!(
                "[/Script/ShooterGame.ShooterGameUserSettings]\r\nMouseSensitivity={sensitivity}\r\n"
            ),
        )
        .unwrap();
    }

    fn cloud(
        sensitivity: f64,
        extra: bool,
        bindings: serde_json::Value,
    ) -> String {
        let mut floats = vec![
            json!({"settingEnum": "EAresFloatSettingName::MouseSensitivity", "value": sensitivity}),
        ];
        if extra {
            floats.push(
                json!({"settingEnum": "EAresFloatSettingName::SomeOtherSetting", "value": 0.9}),
            );
        }
        portable::encode_share_cloud(&json!({
            "floatSettings": floats,
            "boolSettings": [],
            "actionMappings": bindings
        }))
        .unwrap()
    }

    #[test]
    fn cross_account_native_transfer_merges_cloud_and_preserves_destination() {
        let target_subject = uuid::Uuid::new_v4().to_string();
        let source_subject = uuid::Uuid::new_v4().to_string();
        let source = TempDir::new("cross-src");
        let target = TempDir::new("cross-dst");
        account(source.path(), &source_subject, "0.7");
        account(target.path(), &target_subject, "0.3");
        let selected = cloud(0.7, false, json!([]));
        let previous = cloud(
            0.3,
            true,
            json!([{"name": "Ability1", "key": "C", "bindIndex": 0}]),
        );
        let plan = portable_local::Plan::prepare_native(
            source.path(),
            target.path(),
            &target_subject,
            Some(&source_subject),
        )
        .unwrap();
        assert!(!plan.full_restore());
        let intended = native_cloud_target(&plan, selected, &previous).unwrap();
        let merged: serde_json::Value = portable::decode_share_cloud(&intended).unwrap();
        let floats = merged["floatSettings"].as_array().unwrap();
        let sensitivity = floats
            .iter()
            .find(|f| f["settingEnum"] == "EAresFloatSettingName::MouseSensitivity")
            .unwrap();
        assert_eq!(sensitivity["value"], json!(0.7));
        assert!(floats
            .iter()
            .any(|f| f["settingEnum"] == "EAresFloatSettingName::SomeOtherSetting"));
        // Bindings vazios da origem não apagam os do destino.
        assert_eq!(merged["actionMappings"][0]["key"], json!("C"));
        plan.commit().unwrap();
        let restored = std::fs::read_to_string(
            target
                .path()
                .join(format!("{target_subject}-ap/WindowsClient/GameUserSettings.ini")),
        )
        .unwrap();
        assert!(restored.contains("MouseSensitivity=0.7"));
    }

    #[test]
    fn same_account_native_restore_uses_profile_cloud() {
        let subject = uuid::Uuid::new_v4().to_string();
        let source = TempDir::new("same-src");
        let target = TempDir::new("same-dst");
        account(source.path(), &subject, "0.7");
        account(target.path(), &subject, "0.3");
        let selected = cloud(
            0.7,
            true,
            json!([{"name": "Ability1", "key": "Q", "bindIndex": 0}]),
        );
        let previous = cloud(
            0.3,
            true,
            json!([{"name": "Ability1", "key": "C", "bindIndex": 0}]),
        );
        let plan =
            portable_local::Plan::prepare_native(source.path(), target.path(), &subject, Some(&subject))
                .unwrap();
        assert!(plan.full_restore());
        assert_eq!(
            native_cloud_target(&plan, selected.clone(), &previous).unwrap(),
            selected
        );
    }
}
