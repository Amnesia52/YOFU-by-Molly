//! Единый CleanupSession: откат temp/bak, сброс PID/пути, сигнал UI очистить переменные.

use parking_lot::Mutex;
use serde::Serialize;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::OnceLock;
use tauri::{AppHandle, Emitter, Manager};

/// Отмена фоновых опросов / soft-cancel между сессиями.
static CANCEL_POLLS: AtomicBool = AtomicBool::new(false);
static CURRENT_PID: AtomicU32 = AtomicU32::new(0);
/// Единый CDP-порт сессии (_currentCdpPort): найденный или выделенный при рестарте.
static CURRENT_CDP_PORT: AtomicU32 = AtomicU32::new(0);

#[derive(Debug, Default)]
struct ArtifactStore {
    /// Созданные временные файлы (orb_hook.js и т.п.) — удалить.
    created_temp_files: HashSet<PathBuf>,
    /// Изменённые файлы, у которых есть .bak (оригинал → bak).
    /// При cleanup: bak → оригинал, затем удалить bak.
    backed_up_files: HashSet<PathBuf>,
    current_process_path: Option<String>,
    current_app_folder: Option<String>,
}

fn store() -> &'static Mutex<ArtifactStore> {
    static S: OnceLock<Mutex<ArtifactStore>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(ArtifactStore::default()))
}

pub fn request_cancel_polls() {
    CANCEL_POLLS.store(true, Ordering::SeqCst);
}

pub fn clear_cancel_polls() {
    CANCEL_POLLS.store(false, Ordering::SeqCst);
}

pub fn polls_cancelled() -> bool {
    CANCEL_POLLS.load(Ordering::SeqCst)
}

pub fn set_current_target(pid: Option<u32>, path: Option<&str>, app_folder: Option<&str>) {
    CURRENT_PID.store(pid.unwrap_or(0), Ordering::SeqCst);
    let mut g = store().lock();
    g.current_process_path = path.map(|s| s.to_string());
    g.current_app_folder = app_folder.map(|s| s.to_string());
}

pub fn set_current_cdp_port(port: Option<u16>) {
    CURRENT_CDP_PORT.store(u32::from(port.unwrap_or(0)), Ordering::SeqCst);
}

pub fn current_cdp_port() -> Option<u16> {
    let p = CURRENT_CDP_PORT.load(Ordering::SeqCst);
    if p == 0 || p > u32::from(u16::MAX) {
        None
    } else {
        Some(p as u16)
    }
}

#[allow(dead_code)]
pub fn current_pid() -> Option<u32> {
    let p = CURRENT_PID.load(Ordering::SeqCst);
    if p == 0 {
        None
    } else {
        Some(p)
    }
}

#[allow(dead_code)]
pub fn current_process_path() -> Option<String> {
    store().lock().current_process_path.clone()
}

pub fn track_temp_file(path: impl AsRef<Path>) {
    let p = path.as_ref().to_path_buf();
    if p.as_os_str().is_empty() {
        return;
    }
    store().lock().created_temp_files.insert(p);
}

pub fn track_backup(original: impl AsRef<Path>, bak: impl AsRef<Path>) {
    let _ = bak;
    let orig = original.as_ref().to_path_buf();
    if orig.as_os_str().is_empty() {
        return;
    }
    store().lock().backed_up_files.insert(orig);
}

/// Зарегистрировать bak рядом с файлом (package.json.bak / index.html.bak).
fn bak_path_for(original: &Path) -> PathBuf {
    let name = original
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("file");
    original.with_file_name(format!("{name}.bak"))
}

fn restore_from_bak(original: &Path) {
    let bak = bak_path_for(original);
    if bak.is_file() {
        let _ = fs::copy(&bak, original);
        let _ = fs::remove_file(&bak);
    }
}

fn remove_temp(path: &Path) {
    if path.is_file() {
        let _ = fs::remove_file(path);
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanupResult {
    pub ok: bool,
    pub temps_removed: usize,
    pub backups_restored: usize,
    pub message: String,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct CleanupOpts {
    /// true = оставить orb_hook.js / inject (Избранное/История) для мгновенного reconnect
    pub preserve_hook: bool,
}

/// ResetToInitialState — флаги + UI (+ файлы если !preserve_hook).
pub fn cleanup_session(app: Option<&AppHandle>, opts: CleanupOpts) -> CleanupResult {
    // 1) отмена опросов + сброс connection-флагов
    request_cancel_polls();
    crate::nw_inject::reset_connection_state();

    if let Some(app) = app {
        if let Some(mem) = app.try_state::<crate::memory::AppMemory>() {
            let _ = mem.clear_live_state();
        }
        let _ = crate::window_ctl::hide_panel_window(app.clone());
        let _ = crate::orb_native::hide_native_orb();
        let _ = app.emit(
            "yofu://session-cleanup",
            serde_json::json!({ "fullUiReset": true, "removeHooks": !opts.preserve_hook }),
        );
    } else if let Some(app) = crate::orb_native::try_app_handle() {
        if let Some(mem) = app.try_state::<crate::memory::AppMemory>() {
            let _ = mem.clear_live_state();
        }
        let _ = crate::window_ctl::hide_panel_window(app.clone());
        let _ = crate::orb_native::hide_native_orb();
        let _ = app.emit(
            "yofu://session-cleanup",
            serde_json::json!({ "fullUiReset": true, "removeHooks": !opts.preserve_hook }),
        );
    }

    let (temps, backs, app_folder) = {
        let mut g = store().lock();
        let folder = g.current_app_folder.clone();
        g.current_process_path = None;
        if opts.preserve_hook {
            // оставляем трекинг хуков — не drain temp/bak
            (Vec::new(), Vec::new(), folder)
        } else {
            let temps: Vec<PathBuf> = g.created_temp_files.drain().collect();
            let backs: Vec<PathBuf> = g.backed_up_files.drain().collect();
            g.current_app_folder = None;
            (temps, backs, folder)
        }
    };

    let mut temps_removed = 0usize;
    let mut backups_restored = 0usize;

    if !opts.preserve_hook {
        for t in &temps {
            remove_temp(t);
            if !t.exists() {
                temps_removed += 1;
            }
        }
        for orig in &backs {
            // package.json с CDP-флагами НЕ откатываем — флаги живут навсегда
            if is_package_json(orig) {
                continue;
            }
            if bak_path_for(orig).is_file() {
                restore_from_bak(orig);
                backups_restored += 1;
            }
        }
        if let Some(folder) = app_folder.as_deref() {
            cleanup_known_in_folder(Path::new(folder), &mut temps_removed, &mut backups_restored);
        }
    } else if let Some(folder) = app_folder {
        // PID сбрасываем, папку оставляем в store для следующего connect
        store().lock().current_app_folder = Some(folder);
    }

    CURRENT_PID.store(0, Ordering::SeqCst);
    CURRENT_CDP_PORT.store(0, Ordering::SeqCst);
    clear_cancel_polls();

    CleanupResult {
        ok: true,
        temps_removed,
        backups_restored,
        message: if opts.preserve_hook {
            "Disconnect: UI сброшен, orb_hook сохранён".into()
        } else {
            format!("Сброс · хуки сняты: temp×{temps_removed}, bak×{backups_restored}")
        },
    }
}

/// «Снять хуки» = полный ResetToInitialState + удаление orb_hook / bak.
pub fn purge_hooks(app: Option<&AppHandle>) -> CleanupResult {
    cleanup_session(app, CleanupOpts { preserve_hook: false })
}

fn is_package_json(path: &Path) -> bool {
    path.file_name()
        .and_then(|s| s.to_str())
        .map(|n| n.eq_ignore_ascii_case("package.json"))
        .unwrap_or(false)
}

fn cleanup_known_in_folder(folder: &Path, temps: &mut usize, backs: &mut usize) {
    let _ = backs;
    let candidates_temp = [
        folder.join("orb_hook.js"),
        folder.join("www").join("orb_hook.js"),
        folder.join("package.json").parent().unwrap_or(folder).join("orb_hook.js"),
    ];
    // package.json / package.json.bak НЕ трогаем: --remote-debugging-port=9222 остаётся навсегда
    let pkg_root = folder.join("package.json");
    let pkg_www = folder.join("www").join("package.json");
    for pkg in [&pkg_root, &pkg_www] {
        if let Some(parent) = pkg.parent() {
            let hook = parent.join("orb_hook.js");
            if hook.is_file() {
                remove_temp(&hook);
                *temps += 1;
            }
        }
    }
    for t in &candidates_temp {
        if t.is_file() {
            remove_temp(t);
            *temps += 1;
        }
    }
    let index = folder.join("www").join("index.html");
    let index_bak = folder.join("www").join("index.html.bak");
    if index_bak.is_file() {
        restore_from_bak(&index);
        *backs += 1;
    }
}

#[tauri::command]
pub async fn cleanup_session_cmd(preserve_hook: Option<bool>) -> Result<CleanupResult, String> {
    let app = crate::orb_native::try_app_handle();
    Ok(cleanup_session(
        app.as_ref(),
        CleanupOpts {
            preserve_hook: preserve_hook.unwrap_or(true),
        },
    ))
}

#[tauri::command]
pub async fn purge_hooks_cmd() -> Result<CleanupResult, String> {
    let app = crate::orb_native::try_app_handle();
    Ok(purge_hooks(app.as_ref()))
}

/// Вызов при закрытии приложения — всегда снимаем хуки (утилита уходит).
pub fn cleanup_on_app_exit() {
    request_cancel_polls();
    crate::nw_inject::reset_connection_state();
    let (temps, backs, folder) = {
        let mut g = store().lock();
        (
            g.created_temp_files.drain().collect::<Vec<_>>(),
            g.backed_up_files.drain().collect::<Vec<_>>(),
            g.current_app_folder.take(),
        )
    };
    for t in temps {
        remove_temp(&t);
    }
    for orig in backs {
        if is_package_json(&orig) {
            continue;
        }
        restore_from_bak(&orig);
    }
    if let Some(folder) = folder {
        let mut a = 0;
        let mut b = 0;
        cleanup_known_in_folder(Path::new(&folder), &mut a, &mut b);
    }
    CURRENT_PID.store(0, Ordering::SeqCst);
    CURRENT_CDP_PORT.store(0, Ordering::SeqCst);
    let _ = crate::orb_native::hide_native_orb();
}
