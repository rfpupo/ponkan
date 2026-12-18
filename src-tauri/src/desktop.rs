//! Native desktop lifecycle and preferences.
use crate::{profiles, trash};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Mutex,
    },
    time::Duration,
};
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize,
};
use tauri_plugin_autostart::ManagerExt;
type R<T> = Result<T, String>;
static PREF_LOCK: Mutex<()> = Mutex::new(());
static BUSY: AtomicUsize = AtomicUsize::new(0);
static EXITING: AtomicBool = AtomicBool::new(false);
pub struct Operation<'a> {
    busy: &'a AtomicUsize,
    file: Option<fs::File>,
}
impl Drop for Operation<'_> {
    fn drop(&mut self) {
        drop(self.file.take());
        self.busy.store(0, Ordering::SeqCst);
    }
}
fn acquire_operation<'a>(busy: &'a AtomicUsize, exiting: &AtomicBool) -> R<Operation<'a>> {
    if exiting.load(Ordering::SeqCst) {
        return Err("O aplicativo está encerrando.".into());
    }
    busy.compare_exchange(0, 1, Ordering::SeqCst, Ordering::SeqCst)
        .map_err(|_| "Outra operação está em andamento.")?;
    let guard = Operation { busy, file: None };
    if exiting.load(Ordering::SeqCst) {
        return Err("O aplicativo está encerrando.".into());
    }
    Ok(guard)
}
pub fn operation() -> R<Operation<'static>> {
    let mut guard = acquire_operation(&BUSY, &EXITING)?;
    guard.file = Some(crate::storage_lock::acquire_at(
        &profiles::data_root()?,
        "library.lock",
    )?);
    profiles::recover_saves()?;
    Ok(guard)
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub start_minimized: bool,
    pub close_to_tray: bool,
    pub retention_days: u16,
    pub language: String,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            start_minimized: true,
            close_to_tray: true,
            retention_days: 7,
            language: "pt-BR".into(),
        }
    }
}
#[derive(Serialize)]
pub struct DesktopState {
    #[serde(flatten)]
    pub preferences: Preferences,
    pub autostart: bool,
}
fn path() -> R<std::path::PathBuf> {
    Ok(profiles::data_root()?.join("desktop-preferences.json"))
}
fn read() -> R<Preferences> {
    let p = path()?;
    if !p.exists() {
        return Ok(Preferences::default());
    }
    let b = fs::read(p).map_err(|e| e.to_string())?;
    let s: Preferences =
        serde_json::from_slice(&b).map_err(|_| "Preferências de desktop inválidas.")?;
    if ![0, 1, 7, 15, 30, 60, 90].contains(&s.retention_days)
        || !["pt-BR", "en-US", "es-ES"].contains(&s.language.as_str())
    {
        return Err("Preferências de desktop inválidas.".into());
    }
    Ok(s)
}
/// Geometria persistida da janela principal (pixels físicos).
#[derive(Clone, Copy, Serialize, Deserialize)]
struct WindowState {
    width: u32,
    height: u32,
    x: i32,
    y: i32,
    maximized: bool,
}

static NORMAL_BOUNDS: Mutex<Option<WindowState>> = Mutex::new(None);
static SAVE_PENDING: AtomicBool = AtomicBool::new(false);

fn window_state_path() -> R<std::path::PathBuf> {
    Ok(profiles::data_root()?.join("window-state.json"))
}

fn read_window_state() -> Option<WindowState> {
    let p = window_state_path().ok()?;
    let b = fs::read(p).ok()?;
    serde_json::from_slice(&b).ok()
}

fn current_bounds(window: &tauri::WebviewWindow) -> Option<WindowState> {
    // Janela minimizada reporta geometria sentinela (ex.: y=-32768); não persistir.
    if window.is_minimized().unwrap_or(false) {
        return None;
    }
    let size = window.inner_size().ok()?;
    let pos = window.outer_position().ok()?;
    Some(WindowState {
        width: size.width,
        height: size.height,
        x: pos.x,
        y: pos.y,
        maximized: false,
    })
}

fn save_window_state(window: &tauri::WebviewWindow) {
    let maximized = window.is_maximized().unwrap_or(false);
    // Maximizado: preserva a geometria normal anterior para o restaurar.
    let mut bounds = NORMAL_BOUNDS
        .lock()
        .ok()
        .and_then(|g| *g)
        .or_else(|| current_bounds(window));
    if let Some(b) = bounds.as_mut() {
        b.maximized = maximized;
        if let Ok(p) = window_state_path() {
            let _ = trash::atomic_json(&p, b);
        }
    }
}

fn schedule_save(app: &AppHandle) {
    if SAVE_PENDING.swap(true, Ordering::SeqCst) {
        return;
    }
    let handle = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(500));
        SAVE_PENDING.store(false, Ordering::SeqCst);
        if let Some(w) = handle.get_webview_window("main") {
            save_window_state(&w);
        }
    });
}

/// Restaura tamanho/posição/estado, mantendo a janela dentro da área visível.
fn restore_window_state(app: &AppHandle) {
    let Some(w) = app.get_webview_window("main") else {
        return;
    };
    let Some(s) = read_window_state() else {
        if let Ok(mut g) = NORMAL_BOUNDS.lock() {
            *g = current_bounds(&w);
        }
        return;
    };
    let scale = w.scale_factor().unwrap_or(1.0);
    let min_w = (1060.0 * scale).round() as u32;
    let min_h = (600.0 * scale).round() as u32;
    let monitors = w.available_monitors().unwrap_or_default();
    let cx = s.x + s.width as i32 / 2;
    let cy = s.y + s.height as i32 / 2;
    let primary = w.primary_monitor().ok().flatten();
    let mon = monitors
        .iter()
        .find(|m| {
            let p = m.position();
            let sz = m.size();
            cx >= p.x && cx < p.x + sz.width as i32 && cy >= p.y && cy < p.y + sz.height as i32
        })
        .or(primary.as_ref());
    let mut width = s.width.max(min_w);
    let mut height = s.height.max(min_h);
    let mut x = s.x;
    let mut y = s.y;
    if let Some(m) = mon {
        let mp = m.position();
        let ms = m.size();
        width = width.min(ms.width);
        height = height.min(ms.height);
        x = x.clamp(mp.x, mp.x + ms.width as i32 - width as i32);
        y = y.clamp(mp.y, mp.y + ms.height as i32 - height as i32);
    }
    let _ = w.set_size(PhysicalSize::new(width, height));
    let _ = w.set_position(PhysicalPosition::new(x, y));
    if let Ok(mut g) = NORMAL_BOUNDS.lock() {
        *g = Some(WindowState {
            width,
            height,
            x,
            y,
            maximized: false,
        });
    }
    if s.maximized {
        let _ = w.maximize();
    }
}

pub fn get(app: &AppHandle) -> R<DesktopState> {
    let _g = PREF_LOCK
        .lock()
        .map_err(|_| "Preferências indisponíveis.")?;
    Ok(DesktopState {
        preferences: read()?,
        autostart: app.autolaunch().is_enabled().map_err(|e| e.to_string())?,
    })
}
struct TrayMenu {
    open: MenuItem<tauri::Wry>,
    settings: MenuItem<tauri::Wry>,
    quit: MenuItem<tauri::Wry>,
}
fn labels(lang: &str) -> [&'static str; 3] {
    match lang {
        "en-US" => ["Open pon//kan.", "Settings", "Quit"],
        "es-ES" => ["Abrir pon//kan.", "Configuración", "Salir"],
        _ => ["Abrir pon//kan.", "Configurações", "Encerrar"],
    }
}
pub fn update(app: &AppHandle, key: &str, value: serde_json::Value) -> R<DesktopState> {
    let _g = PREF_LOCK
        .lock()
        .map_err(|_| "Preferências indisponíveis.")?;
    let mut s = read()?;
    match key {
        "autostart" => {
            if value.as_bool().ok_or("Preferência inválida.")? {
                app.autolaunch().enable()
            } else {
                app.autolaunch().disable()
            }
            .map_err(|e| e.to_string())?;
        }
        "start_minimized" => s.start_minimized = value.as_bool().ok_or("Preferência inválida.")?,
        "close_to_tray" => s.close_to_tray = value.as_bool().ok_or("Preferência inválida.")?,
        "retention_days" => {
            s.retention_days = value
                .as_u64()
                .and_then(|n| u16::try_from(n).ok())
                .filter(|n| [0, 1, 7, 15, 30, 60, 90].contains(n))
                .ok_or("Prazo inválido.")?
        }
        "language" => {
            s.language = value
                .as_str()
                .filter(|x| ["pt-BR", "en-US", "es-ES"].contains(x))
                .ok_or("Idioma inválido.")?
                .into()
        }
        _ => return Err("Preferência inválida.".into()),
    }
    if key != "autostart" {
        trash::atomic_json(&path()?, &s)?;
    }
    if key == "language" {
        if let Some(m) = app.try_state::<TrayMenu>() {
            let l = labels(&s.language);
            let _ = m.open.set_text(l[0]);
            let _ = m.settings.set_text(l[1]);
            let _ = m.quit.set_text(l[2]);
        }
    }
    Ok(DesktopState {
        preferences: s,
        autostart: app.autolaunch().is_enabled().map_err(|e| e.to_string())?,
    })
}
pub fn show(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}
pub fn quit(app: &AppHandle) {
    if EXITING.swap(true, Ordering::SeqCst) {
        return;
    }
    if BUSY.load(Ordering::SeqCst) > 0 {
        EXITING.store(false, Ordering::SeqCst);
        show(app);
        let _ = app.emit("ponkan-desktop-busy", ());
        return;
    }
    if let Some(w) = app.get_webview_window("main") {
        save_window_state(&w);
    }
    app.exit(0)
}
pub fn on_window_event(window: &tauri::Window, event: &tauri::WindowEvent) {
    if window.label() != "main" {
        return;
    }
    match event {
        tauri::WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            if let Some(w) = window.app_handle().get_webview_window("main") {
                save_window_state(&w);
            }
            if read().map(|s| s.close_to_tray).unwrap_or(true) {
                let _ = window.hide();
            } else {
                quit(window.app_handle())
            }
        }
        tauri::WindowEvent::Resized(_) | tauri::WindowEvent::Moved(_) => {
            if let Some(w) = window.app_handle().get_webview_window("main") {
                if !w.is_maximized().unwrap_or(false) {
                    if let Some(b) = current_bounds(&w) {
                        if let Ok(mut g) = NORMAL_BOUNDS.lock() {
                            *g = Some(b);
                        }
                    }
                }
                schedule_save(window.app_handle());
            }
        }
        _ => {}
    }
}
fn cleanup(app: &AppHandle) {
    // The same gate protects interactive writes and background retention.
    let Ok(_operation) = operation() else { return };
    if let Ok(_g) = PREF_LOCK.lock() {
        if let Ok(p) = read() {
            match trash::expire(p.retention_days) {
                Ok(ids) if !ids.is_empty() => {
                    let _ = app.emit("ponkan-trash-changed", ());
                }
                Err(e) => eprintln!("Trash cleanup: {e}"),
                _ => {}
            }
        }
    }
}
pub fn setup(app: &mut tauri::App) -> R<()> {
    let startup_operation = operation()?;
    let s = read().unwrap_or_default();
    let l = labels(&s.language);
    let open = MenuItem::with_id(app, "ponkan-open", l[0], true, None::<&str>)
        .map_err(|e| e.to_string())?;
    let settings = MenuItem::with_id(app, "ponkan-settings", l[1], true, None::<&str>)
        .map_err(|e| e.to_string())?;
    let quit_item = MenuItem::with_id(app, "ponkan-quit", l[2], true, None::<&str>)
        .map_err(|e| e.to_string())?;
    let menu = Menu::with_items(app, &[&open, &settings, &quit_item]).map_err(|e| e.to_string())?;
    let icon = app
        .default_window_icon()
        .cloned()
        .ok_or("Ícone do aplicativo ausente.")?;
    TrayIconBuilder::with_id("ponkan-tray")
        .icon(icon)
        .tooltip("pon//kan.")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "ponkan-open" => show(app),
            "ponkan-settings" => {
                show(app);
                let _ = app.emit("ponkan-open-settings", ());
            }
            "ponkan-quit" => quit(app),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show(tray.app_handle())
            }
        })
        .build(app)
        .map_err(|e| e.to_string())?;
    app.manage(TrayMenu {
        open,
        settings,
        quit: quit_item,
    });
    let args: Vec<_> = std::env::args().skip(1).collect();
    let startup = args.iter().any(|x| x == "--autostart");
    restore_window_state(app.handle());
    if !startup || !s.start_minimized || args.iter().any(|x| x.starts_with("ponkan")) {
        show(app.handle())
    }
    // Fail closed if a move recovery cannot be completed.
    let recovery = trash::recover();
    drop(startup_operation);
    match recovery {
        Ok(()) => {
            let handle = app.handle().clone();
            std::thread::spawn(move || loop {
                cleanup(&handle);
                std::thread::sleep(Duration::from_secs(3600));
            });
        }
        Err(e) => eprintln!("Trash recovery: {e}"),
    }
    Ok(())
}

