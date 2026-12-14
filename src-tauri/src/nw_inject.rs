//! NwInjectBridge: CDP (авто-порт по PID) → fallback inject-js-end → :19222

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};
use tauri::{Emitter, Manager};

pub const ORB_HOOK_PORT: u16 = 19222;
const HOOK_FILE: &str = "orb_hook.js";
const PKG_NAME: &str = "package.json";
const PKG_BAK: &str = "package.json.bak";
const INDEX_BAK: &str = "index.html.bak";
const HOOK_SOURCE: &str = include_str!("../resources/orb_hook.js");
const SCRIPT_TAG: &str = r#"<script src="orb_hook.js"></script>"#;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NwVar {
    pub path: String,
    #[serde(rename = "type")]
    pub typ: String,
    pub value: Value,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NwHookStatus {
    pub ok: bool,
    pub app_folder: String,
    pub package_json: String,
    pub hook_installed: bool,
    pub bak_exists: bool,
    pub alive: bool,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NwConnectResult {
    pub ok: bool,
    /// "cdp" | "hook" | "needs_cdp_restart" | "needs_bridge"
    pub mode: String,
    pub port: u16,
    pub pid: Option<u32>,
    pub exe: Option<String>,
    pub workdir: Option<String>,
    pub title: Option<String>,
    pub url: Option<String>,
    pub message: String,
    /// Нужен перезапуск (CDP через package.json или JS-мост).
    #[serde(default)]
    pub needs_restart: bool,
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_millis(500))
        .timeout_read(Duration::from_secs(4))
        .timeout_write(Duration::from_secs(4))
        .build()
}

fn find_package_json(app_folder: &Path) -> Result<PathBuf, String> {
    let root = app_folder.join(PKG_NAME);
    if root.is_file() {
        return Ok(root);
    }
    let www = app_folder.join("www").join(PKG_NAME);
    if www.is_file() {
        return Ok(www);
    }
    Err(format!(
        "package.json не найден в {} или {}/www/",
        app_folder.display(),
        app_folder.display()
    ))
}

fn hook_path_near(pkg: &Path) -> PathBuf {
    pkg.parent()
        .unwrap_or_else(|| Path::new("."))
        .join(HOOK_FILE)
}

fn bak_path_near(pkg: &Path) -> PathBuf {
    pkg.parent()
        .unwrap_or_else(|| Path::new("."))
        .join(PKG_BAK)
}

fn write_pretty_json(path: &Path, v: &Value) -> Result<(), String> {
    let out = serde_json::to_string_pretty(v).map_err(|e| e.to_string())?;
    let out = if out.ends_with('\n') {
        out
    } else {
        format!("{out}\n")
    };
    fs::write(path, out).map_err(|e| format!("{}: {e}", path.display()))
}

fn ping_alive() -> bool {
    let url = format!("http://127.0.0.1:{ORB_HOOK_PORT}/ping");
    match agent().get(&url).call() {
        Ok(resp) => resp
            .into_json::<Value>()
            .ok()
            .and_then(|v| v.get("ok").and_then(|x| x.as_bool()))
            .unwrap_or(false),
        Err(_) => false,
    }
}

fn wait_hook(timeout: Duration) -> bool {
    let deadline = std::time::Instant::now() + timeout;
    while std::time::Instant::now() < deadline {
        if ping_alive() {
            return true;
        }
        thread::sleep(Duration::from_millis(250));
    }
    false
}

fn resolve_live_pid(pid: Option<u32>, exe: &Path, prefer_foreground: bool) -> Option<u32> {
    // Явный PID из UI / detect — всегда важнее foreground (при клике Connect
    // активное окно часто само YOFU → старая логика читала чужой CommandLine).
    if let Some(p) = pid.filter(|&p| p != 0).filter(|&p| crate::process::process_alive(p)) {
        if !crate::process::exe_path_for_pid(p)
            .ok()
            .is_some_and(|e| crate::process::is_blacklisted_path(&e))
        {
            return Some(p);
        }
    }
    if let Some(p) = crate::process::pids_for_exe_path(&exe.display().to_string())
        .into_iter()
        .find(|&p| crate::process::process_alive(p))
    {
        return Some(p);
    }
    if prefer_foreground {
        if let Some(fg) = crate::process::foreground_target() {
            if crate::process::process_alive(fg.pid)
                && !crate::process::is_blacklisted_path(&fg.path)
            {
                return Some(fg.pid);
            }
        }
    }
    None
}

fn patch_package_for_hook(pkg: &Path) -> Result<(), String> {
    let bak = bak_path_near(pkg);
    if !bak.exists() {
        fs::copy(pkg, &bak).map_err(|e| format!("package.json.bak: {e}"))?;
    }
    crate::session_cleanup::track_backup(pkg, &bak);

    let raw = fs::read_to_string(pkg).map_err(|e| format!("Чтение package.json: {e}"))?;
    let mut v: Value =
        serde_json::from_str(&raw).map_err(|e| format!("package.json JSON: {e}"))?;
    let obj = v
        .as_object_mut()
        .ok_or_else(|| "package.json: корень не объект".to_string())?;

    obj.insert("nodejs".into(), json!(true));
    obj.insert("inject-js-end".into(), json!(HOOK_FILE));

    let webkit = obj.entry("webkit".to_string()).or_insert_with(|| json!({}));
    if let Some(w) = webkit.as_object_mut() {
        w.insert("nodejs".into(), json!(true));
    } else {
        *webkit = json!({ "nodejs": true });
    }

    write_pretty_json(pkg, &v)
}

fn inject_www_index(app_folder: &Path) -> Result<bool, String> {
    let www = app_folder.join("www");
    let index = www.join("index.html");
    if !(www.is_dir() && index.is_file()) {
        return Ok(false);
    }

    let bak = www.join(INDEX_BAK);
    if !bak.exists() {
        fs::copy(&index, &bak).map_err(|e| format!("index.html.bak: {e}"))?;
    }
    crate::session_cleanup::track_backup(&index, &bak);

    let www_hook = www.join(HOOK_FILE);
    fs::write(&www_hook, HOOK_SOURCE).map_err(|e| format!("www/{HOOK_FILE}: {e}"))?;
    crate::session_cleanup::track_temp_file(&www_hook);

    let mut html = fs::read_to_string(&index).map_err(|e| format!("index.html: {e}"))?;
    let already = html.contains("orb_hook.js")
        || html.to_ascii_lowercase().contains(r#"src="orb_hook.js""#);
    if !already {
        if let Some(pos) = html.to_ascii_lowercase().rfind("</body>") {
            html.insert_str(pos, &format!("  {SCRIPT_TAG}\n"));
        } else {
            html.push_str(&format!("\n{SCRIPT_TAG}\n"));
        }
        fs::write(&index, html).map_err(|e| format!("Запись index.html: {e}"))?;
    }
    Ok(true)
}

/// InstallHook(appFolder): nodejs + inject-js-end + optional www/index.html
pub fn install_hook(app_folder: &str) -> Result<NwHookStatus, String> {
    let folder = PathBuf::from(app_folder);
    if !folder.is_dir() {
        return Err(format!("Папка не найдена: {app_folder}"));
    }
    let pkg = find_package_json(&folder)?;
    let hook = hook_path_near(&pkg);
    let bak = bak_path_near(&pkg);

    fs::write(&hook, HOOK_SOURCE).map_err(|e| format!("Запись {HOOK_FILE}: {e}"))?;
    crate::session_cleanup::track_temp_file(&hook);
    // дубликат в корень приложения (рядом с .exe), если package.json в www/
    let root_hook = folder.join(HOOK_FILE);
    if root_hook != hook {
        let _ = fs::write(&root_hook, HOOK_SOURCE);
        crate::session_cleanup::track_temp_file(&root_hook);
    }

    patch_package_for_hook(&pkg)?;
    let _ = inject_www_index(&folder);
    crate::session_cleanup::set_current_target(None, None, Some(&folder.display().to_string()));

    let alive = ping_alive();
    Ok(NwHookStatus {
        ok: true,
        app_folder: folder.display().to_string(),
        package_json: pkg.display().to_string(),
        hook_installed: true,
        bak_exists: bak.exists(),
        alive,
        message: format!(
            "Установлен hook (nodejs + inject-js-end{}).{}",
            if folder.join("www").join("index.html").is_file() {
                " + www/index.html"
            } else {
                ""
            },
            if alive {
                " Hook уже отвечает."
            } else {
                " Перезапустите игру."
            }
        ),
    })
}

/// UninstallHook(appFolder)
pub fn uninstall_hook(app_folder: &str) -> Result<NwHookStatus, String> {
    let folder = PathBuf::from(app_folder);
    let pkg = find_package_json(&folder).or_else(|_| {
        let root_bak = folder.join(PKG_BAK);
        let www_bak = folder.join("www").join(PKG_BAK);
        if root_bak.is_file() {
            Ok(folder.join(PKG_NAME))
        } else if www_bak.is_file() {
            Ok(folder.join("www").join(PKG_NAME))
        } else {
            Err(format!("package.json / bak не найдены в {app_folder}"))
        }
    })?;
    let bak = bak_path_near(&pkg);
    let hook = hook_path_near(&pkg);

    // CDP chromium-args (--remote-debugging-port=9222) НЕ откатываем.
    // Снимаем только inject-js-end / hook; bak package.json не восстанавливаем.
    if pkg.is_file() {
        if let Ok(raw) = fs::read_to_string(&pkg) {
            if let Ok(mut v) = serde_json::from_str::<Value>(&raw) {
                if let Some(obj) = v.as_object_mut() {
                    obj.remove("inject-js-end");
                }
                let _ = write_pretty_json(&pkg, &v);
            }
        }
    }
    let _ = bak; // оставляем на диске, без restore

    let _ = fs::remove_file(&hook);
    let _ = fs::remove_file(folder.join(HOOK_FILE));
    let www_hook = folder.join("www").join(HOOK_FILE);
    let _ = fs::remove_file(&www_hook);

    let index = folder.join("www").join("index.html");
    let index_bak = folder.join("www").join(INDEX_BAK);
    if index_bak.is_file() {
        let _ = fs::copy(&index_bak, &index);
        let _ = fs::remove_file(&index_bak);
    }

    Ok(NwHookStatus {
        ok: true,
        app_folder: folder.display().to_string(),
        package_json: pkg.display().to_string(),
        hook_installed: false,
        bak_exists: bak.exists(),
        alive: ping_alive(),
        message: "Hook снят. CDP-флаги в package.json сохранены.".into(),
    })
}

pub fn get_variables() -> Result<Vec<NwVar>, String> {
    let url = format!("http://127.0.0.1:{ORB_HOOK_PORT}/vars");
    let resp = agent().get(&url).call().map_err(|e| {
        format!("GET /vars :{ORB_HOOK_PORT}: {e}. Перезапустите игру после Connect.")
    })?;
    resp.into_json()
        .map_err(|e| format!("/vars JSON: {e}"))
}

pub fn set_variable(path: &str, value: Value) -> Result<NwVar, String> {
    let url = format!("http://127.0.0.1:{ORB_HOOK_PORT}/set");
    let body = json!({ "path": path, "value": value });
    let resp = agent()
        .post(&url)
        .send_json(body)
        .map_err(|e| format!("POST /set :{ORB_HOOK_PORT}: {e}"))?;
    let v: Value = resp.into_json().map_err(|e| format!("/set JSON: {e}"))?;
    if v.get("ok").and_then(|x| x.as_bool()) == Some(false) {
        let err = v
            .get("error")
            .and_then(|x| x.as_str())
            .unwrap_or("set failed");
        return Err(err.into());
    }
    Ok(NwVar {
        path: v
            .get("path")
            .and_then(|x| x.as_str())
            .unwrap_or(path)
            .to_string(),
        typ: v
            .get("type")
            .and_then(|x| x.as_str())
            .unwrap_or("unknown")
            .to_string(),
        value: v.get("value").cloned().unwrap_or(Value::Null),
    })
}

fn resolve_exe(
    pid: Option<u32>,
    exe_path: Option<&str>,
    prefer_foreground: bool,
) -> Result<PathBuf, String> {
    // Без ручного выбора — строго активное окно с заголовком
    if prefer_foreground {
        if let Some(fg) = crate::process::foreground_target() {
            let pb = PathBuf::from(&fg.path);
            if pb.is_file() {
                return Ok(pb);
            }
        }
    }

    if let Some(p) = exe_path.map(str::trim).filter(|s| !s.is_empty()) {
        if !crate::process::is_blacklisted_path(p) {
            let pb = PathBuf::from(p);
            if pb.is_file() {
                return Ok(pb);
            }
            if pb.is_dir() {
                if let Some(exe) = pick_exe_in_dir(&pb) {
                    if !crate::process::is_blacklisted_path(&exe.display().to_string()) {
                        return Ok(exe);
                    }
                }
            }
        }
    }

    if let Some(pid) = pid.filter(|&p| p != 0) {
        let exe = crate::process::exe_path_for_pid(pid)?;
        if !crate::process::is_blacklisted_path(&exe) {
            let pb = PathBuf::from(&exe);
            if pb.is_file() {
                return Ok(pb);
            }
        }
    }

    // fallback: foreground даже если prefer_foreground=false, но путь был blacklist
    if let Some(fg) = crate::process::foreground_target() {
        let pb = PathBuf::from(&fg.path);
        if pb.is_file() {
            return Ok(pb);
        }
    }

    Err("Нет пути к .exe игры (foreground / pid / exePath). Активируйте окно игры.".into())
}

fn pick_exe_in_dir(dir: &Path) -> Option<PathBuf> {
    let Ok(rd) = fs::read_dir(dir) else {
        return None;
    };
    let mut exes: Vec<PathBuf> = rd
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .and_then(|x| x.to_str())
                .map(|x| x.eq_ignore_ascii_case("exe"))
                .unwrap_or(false)
        })
        .collect();
    exes.sort_by_key(|p| {
        let n = p
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        (
            !(n.contains("game") || n.contains("nw") || n.contains("app")),
            n.contains("uninstall") || n.contains("crash"),
            n,
        )
    });
    exes.into_iter().next()
}

fn cdp_meta(port: u16) -> (Option<String>, Option<String>) {
    crate::webjson::cdp_page_meta(port).unwrap_or((None, None))
}

fn norm_exe(path: &Path) -> String {
    path.display()
        .to_string()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_ascii_lowercase()
}

/// Ждём основной процесс с тем же .exe и видимым окном (MainWindowHandle != 0).
fn wait_new_pid(exe: &Path, timeout: Duration) -> Option<u32> {
    let want = norm_exe(exe);
    let want_name = exe
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if let Ok(procs) = crate::process::list_processes() {
            for p in procs {
                if !p.has_window {
                    continue;
                }
                if let Some(path) = p.path.as_deref() {
                    if norm_exe(Path::new(path)) == want {
                        return Some(p.pid);
                    }
                }
                if !want_name.is_empty() && p.name.eq_ignore_ascii_case(&want_name) {
                    return Some(p.pid);
                }
            }
        }
        thread::sleep(Duration::from_millis(250));
    }
    None
}

fn wait_game_hwnd(pid: u32, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if crate::process::find_process_hwnd(pid).is_ok() {
            return true;
        }
        thread::sleep(Duration::from_millis(100));
    }
    false
}

fn rebind_session_and_orb(exe: &Path, new_pid: u32, restore_orb: bool) {
    if let Some(app) = crate::orb_native::try_app_handle() {
        // Строго: после рестарта только свёрнутый ORB (main+panel скрыты).
        crate::window_ctl::keep_orb_only_during_restart(&app);

        if let Some(mem) = app.try_state::<crate::memory::AppMemory>() {
            let _ = mem.rebind_to_pid(new_pid);
        }
        let _ = app.emit(
            "yofu://process-rebound",
            json!({
                "pid": new_pid,
                "exe": exe.display().to_string(),
                "menuOpen": false,
            }),
        );
    }

    if new_pid == 0 {
        return;
    }

    // Дождаться HWND нового окна и обновить целевой PID (WM_ORB_PLACE).
    let _ = wait_game_hwnd(new_pid, Duration::from_secs(5));
    if restore_orb {
        let _ = crate::orb_native::show_native_orb(new_pid);
    } else {
        crate::orb_native::force_place_on_pid(new_pid);
        crate::orb_native::set_orb_visible(true);
    }

    if let Some(app) = crate::orb_native::try_app_handle() {
        crate::window_ctl::keep_orb_only_during_restart(&app);
    }
}

static IS_CONNECTED: AtomicBool = AtomicBool::new(false);
static IS_HOOK_INSTALLED: AtomicBool = AtomicBool::new(false);
/// Инвалидация «старых» клиентов при reconnect / reset.
static CLIENT_GEN: AtomicU64 = AtomicU64::new(1);

fn bump_client_gen() -> u64 {
    CLIENT_GEN.fetch_add(1, Ordering::SeqCst) + 1
}

fn mark_connected(hook: bool) {
    IS_CONNECTED.store(true, Ordering::SeqCst);
    if hook {
        IS_HOOK_INSTALLED.store(true, Ordering::SeqCst);
    }
    let _ = bump_client_gen();
}

fn clear_connection_flags() {
    IS_CONNECTED.store(false, Ordering::SeqCst);
    IS_HOOK_INSTALLED.store(false, Ordering::SeqCst);
    crate::session_cleanup::set_current_cdp_port(None);
    crate::memory::session::end_planned_restart();
}

fn bind_live(
    exe: &Path,
    workdir: &Path,
    pid: Option<u32>,
    mode: &str,
    port: u16,
    title: Option<String>,
    url: Option<String>,
    message: String,
) -> NwConnectResult {
    let live_pid = pid
        .filter(|&p| p != 0)
        .filter(|&p| crate::process::process_alive(p))
        .or_else(|| wait_new_pid(exe, Duration::from_millis(1200)));
    crate::session_cleanup::set_current_target(
        live_pid,
        Some(&exe.display().to_string()),
        Some(&workdir.display().to_string()),
    );
    mark_connected(mode == "hook");
    if crate::orb_native::current_follow_pid() != 0 {
        if let Some(p) = live_pid {
            let _ = crate::orb_native::show_native_orb(p);
        }
    }
    NwConnectResult {
        ok: true,
        mode: mode.into(),
        port,
        pid: live_pid,
        exe: Some(exe.display().to_string()),
        workdir: Some(workdir.display().to_string()),
        title,
        url,
        message,
        needs_restart: false,
    }
}

fn resolve_workdir(exe: &Path, exe_path: Option<&str>) -> Result<PathBuf, String> {
    let mut workdir = crate::cdp_auto::CdpRelauncher::new(exe.to_path_buf())?
        .workdir()
        .to_path_buf();
    if let Some(p) = exe_path.map(str::trim).filter(|s| !s.is_empty()) {
        let pb = PathBuf::from(p);
        if pb.is_dir() {
            workdir = pb;
        }
    }
    Ok(workdir)
}

/// Ожидание CDP после единоразового перезапуска.
const CDP_WAIT: Duration = Duration::from_secs(12);
const CDP_POLL_MS: u64 = 300;

fn set_session_cdp_port(port: u16) {
    crate::session_cleanup::set_current_cdp_port(Some(port));
}

fn pending_result(
    mode: &str,
    port: u16,
    exe: &Path,
    workdir: &Path,
    pid: Option<u32>,
    message: String,
) -> NwConnectResult {
    eprintln!("[YOFU CDP] {message}");
    crate::session_cleanup::set_current_target(
        pid.filter(|&p| p != 0),
        Some(&exe.display().to_string()),
        Some(&workdir.display().to_string()),
    );
    NwConnectResult {
        ok: false,
        mode: mode.into(),
        port,
        pid,
        exe: Some(exe.display().to_string()),
        workdir: Some(workdir.display().to_string()),
        title: None,
        url: None,
        message,
        needs_restart: mode == "needs_cdp_restart" || mode == "needs_bridge",
    }
}

fn bind_cdp(
    exe: &Path,
    workdir: &Path,
    pid: Option<u32>,
    port: u16,
    note: &str,
) -> NwConnectResult {
    set_session_cdp_port(port);
    let (title, url) = cdp_meta(port);
    let _ = crate::cdp_auto::register_watched_app(exe, workdir, None);
    let msg = format!("{note} · {}", crate::cdp_auto::cdp_json_list_url(port));
    eprintln!("[YOFU CDP] {msg}");
    bind_live(exe, workdir, pid, "cdp", port, title, url, msg)
}

fn try_bind_existing_cdp(
    exe: &Path,
    workdir: &Path,
    pid_out: Option<u32>,
    port: u16,
    note: &str,
) -> Option<NwConnectResult> {
    if port == 0 {
        return None;
    }
    let snap = crate::cdp_auto::probe_cdp(port);
    eprintln!("[YOFU CDP] try :{port} · {}", snap.detail);
    if snap.has_ws || snap.version_ok || snap.list_ok {
        return Some(bind_cdp(exe, workdir, pid_out, port, note));
    }
    None
}

/// Connect:
/// 1) живой CDP → bind без рестарта;
/// 2) нет флагов в package.json → дописать 9222 один раз → needs_cdp_restart;
/// 3) флаги уже есть, порт молчит → needs_bridge (без повторного рестарта).
pub fn connect_async(
    pid: Option<u32>,
    exe_path: Option<&str>,
    prefer_foreground: bool,
    known_port: Option<u16>,
) -> Result<NwConnectResult, String> {
    clear_connection_flags();
    let _ = bump_client_gen();

    if let Some(old) = crate::session_cleanup::current_pid() {
        let incoming = pid.filter(|&p| p != 0);
        let switched = incoming.map(|p| p != old).unwrap_or(false);
        if switched || !crate::process::process_alive(old) {
            if let Some(app) = crate::orb_native::try_app_handle() {
                if let Some(mem) = app.try_state::<crate::memory::AppMemory>() {
                    mem.reset_stale_pid(incoming.unwrap_or(0));
                }
            }
            let _ = crate::unity_mono_mem::unity_mono_detach();
            crate::session_cleanup::set_current_target(None, None, None);
        }
    }

    let exe = resolve_exe(pid, exe_path, prefer_foreground)?;
    if crate::process::is_blacklisted_path(&exe.display().to_string()) {
        return Err(format!(
            "Системный/оверлейный процесс отклонён: {}",
            exe.display()
        ));
    }
    let workdir = resolve_workdir(&exe, exe_path)?;
    let live_pid = resolve_live_pid(pid, &exe, prefer_foreground);
    let pid_out = live_pid.or(pid);
    let exe_s = exe.display().to_string();
    let fixed = crate::cdp_auto::FIXED_CDP_PORT;
    eprintln!(
        "[YOFU CDP] connect pid={:?} live={:?} exe={}",
        pid, live_pid, exe_s
    );

    // ——— 1) Живой порт: known / :9222 / LISTEN по PID ———
    let try_ports: Vec<u16> = {
        let mut v = Vec::new();
        if let Some(p) = known_port.filter(|&p| p > 0) {
            v.push(p);
        }
        v.push(fixed);
        if let Some(p) =
            crate::process::find_cdp_port_for_target(live_pid, Some(&exe_s), Some(&workdir))
        {
            if !v.contains(&p) {
                v.push(p);
            }
        }
        v
    };
    for port in try_ports {
        if let Some(r) =
            try_bind_existing_cdp(&exe, &workdir, pid_out, port, "CDP без перезапуска")
        {
            return Ok(r);
        }
    }
    // короткое ожидание на :9222 (приложение уже с флагами могло только стартовать)
    {
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        while std::time::Instant::now() < deadline {
            if let Some(r) =
                try_bind_existing_cdp(&exe, &workdir, pid_out, fixed, "CDP без перезапуска")
            {
                return Ok(r);
            }
            if let Some(port) =
                crate::process::find_cdp_port_for_target(live_pid, Some(&exe_s), Some(&workdir))
            {
                if let Some(r) =
                    try_bind_existing_cdp(&exe, &workdir, pid_out, port, "CDP без перезапуска")
                {
                    return Ok(r);
                }
            }
            thread::sleep(Duration::from_millis(CDP_POLL_MS));
        }
    }

    if ping_alive() {
        return Ok(bind_live(
            &exe,
            &workdir,
            pid_out,
            "hook",
            ORB_HOOK_PORT,
            None,
            None,
            format!("Мост :{ORB_HOOK_PORT} жив — без перезапуска"),
        ));
    }

    let relauncher = crate::cdp_auto::CdpRelauncher::new(exe.clone())?;
    let already_flags = relauncher.package_has_cdp_flags()
        || crate::cdp_auto::folder_has_cdp_flags(&workdir);

    // ——— 2) Флаги уже есть, порт молчит → мост, БЕЗ повторного рестарта ———
    if already_flags {
        eprintln!("[YOFU CDP] chromium-args уже есть, :{fixed} молчит → bridge");
        return Ok(pending_result(
            "needs_bridge",
            ORB_HOOK_PORT,
            &exe,
            &workdir,
            pid_out,
            format!(
                "В package.json уже есть --remote-debugging-port, но :{fixed} не отвечает (сборка без DevTools). Установите JS-мост (orb_hook.js) — без повторного CDP-рестарта."
            ),
        ));
    }

    // ——— 3) Первый раз: дописать 9222 навсегда → один плановый рестарт ———
    let wrote = crate::cdp_auto::ensure_chromium_args(&workdir)?;
    let _ = relauncher.ensure_cdp_in_package()?;
    set_session_cdp_port(fixed);
    eprintln!(
        "[YOFU CDP] first-time chromium-args wrote={wrote} → needs one CDP restart :{fixed}"
    );

    Ok(pending_result(
        "needs_cdp_restart",
        fixed,
        &exe,
        &workdir,
        pid_out,
        format!(
            "В package.json добавлены --remote-debugging-port={fixed} --remote-allow-origins=* (навсегда). Нужен один перезапуск, дальше Connect будет без рестарта."
        ),
    ))
}

/// Единоразовый перезапуск после первой записи флагов → wait :9222.
pub fn activate_cdp_restart(
    pid: Option<u32>,
    exe_path: Option<&str>,
    prefer_foreground: bool,
) -> Result<NwConnectResult, String> {
    let had_orb = crate::orb_native::current_follow_pid() != 0;
    let exe = resolve_exe(pid, exe_path, prefer_foreground)?;
    if crate::process::is_blacklisted_path(&exe.display().to_string()) {
        return Err(format!(
            "Системный/оверлейный процесс отклонён: {}",
            exe.display()
        ));
    }
    let workdir = resolve_workdir(&exe, exe_path)?;
    let relauncher = crate::cdp_auto::CdpRelauncher::new(exe.clone())?;
    let cdp_port = crate::cdp_auto::FIXED_CDP_PORT;

    clear_connection_flags();
    set_session_cdp_port(cdp_port);
    let _ = bump_client_gen();
    crate::memory::session::begin_planned_restart();
    // Плановый рестарт: не уничтожаем ORB и не показываем main.
    if let Some(app) = crate::orb_native::try_app_handle() {
        crate::window_ctl::keep_orb_only_during_restart(&app);
    }
    crate::orb_native::detach_follow_without_cleanup();

    let outcome = (|| -> Result<NwConnectResult, String> {
        // флаги могли уже записать на Connect — допишем если нет
        let _ = crate::cdp_auto::ensure_chromium_args(&workdir);
        let _ = relauncher.ensure_cdp_in_package();

        relauncher.kill_all_same_exe_pub();
        thread::sleep(Duration::from_millis(500));
        if relauncher.spawn_cdp_pub().is_err() {
            relauncher.spawn_plain_pub()?;
        }
        thread::sleep(Duration::from_millis(1000));

        let new_pid = wait_new_pid(&exe, Duration::from_secs(8));
        let (wait_out, last) =
            crate::cdp_auto::wait_cdp_ready(cdp_port, CDP_WAIT, CDP_POLL_MS);
        eprintln!(
            "[YOFU CDP] after one-time restart → {:?} :{} · {}",
            wait_out, cdp_port, last.detail
        );

        let mut active = cdp_port;
        let mut last = last;
        let mut wait_out = wait_out;
        if matches!(wait_out, crate::cdp_auto::CdpWaitOutcome::Silent) {
            if let Some(found) = crate::process::find_cdp_port_for_target(
                new_pid.or(pid),
                Some(&exe.display().to_string()),
                Some(&workdir),
            ) {
                active = found;
                last = crate::cdp_auto::probe_cdp(found);
                wait_out = if last.has_ws {
                    crate::cdp_auto::CdpWaitOutcome::Ready
                } else if last.version_ok || last.list_ok {
                    crate::cdp_auto::CdpWaitOutcome::HttpOnly
                } else {
                    crate::cdp_auto::CdpWaitOutcome::Silent
                };
            }
        }

        match wait_out {
            crate::cdp_auto::CdpWaitOutcome::Silent => {
                // После одного рестарта CDP всё ещё молчит → мост, без ещё одного рестарта
                return Ok(pending_result(
                    "needs_bridge",
                    ORB_HOOK_PORT,
                    &exe,
                    &workdir,
                    new_pid.or(pid),
                    format!(
                        "После перезапуска :{cdp_port} молчит. Установите JS-мост (orb_hook.js)."
                    ),
                ));
            }
            crate::cdp_auto::CdpWaitOutcome::Ready
            | crate::cdp_auto::CdpWaitOutcome::HttpOnly => {
                if !last.has_ws && crate::webjson::cdp_page_meta(active).is_err() {
                    return Ok(pending_result(
                        "cdp_incomplete",
                        active,
                        &exe,
                        &workdir,
                        new_pid.or(pid),
                        last.detail,
                    ));
                }
            }
        }

        crate::session_cleanup::set_current_target(
            new_pid,
            Some(&exe.display().to_string()),
            Some(&workdir.display().to_string()),
        );
        if let Some(p) = new_pid {
            rebind_session_and_orb(&exe, p, had_orb);
        }
        Ok(bind_cdp(
            &exe,
            &workdir,
            new_pid.or(pid),
            active,
            "CDP после единоразового перезапуска",
        ))
    })();

    crate::memory::session::end_planned_restart();
    if matches!(&outcome, Err(_)) {
        clear_connection_flags();
    }
    outcome
}

/// По кнопке UI: orb_hook + перезапуск (_isRestarting) — только после провала CDP.
pub fn activate_live_restart(
    pid: Option<u32>,
    exe_path: Option<&str>,
    prefer_foreground: bool,
) -> Result<NwConnectResult, String> {
    let had_orb = crate::orb_native::current_follow_pid() != 0;
    let exe = resolve_exe(pid, exe_path, prefer_foreground)?;
    if crate::process::is_blacklisted_path(&exe.display().to_string()) {
        return Err(format!(
            "Системный/оверлейный процесс отклонён: {}",
            exe.display()
        ));
    }
    let workdir = resolve_workdir(&exe, exe_path)?;
    let relauncher = crate::cdp_auto::CdpRelauncher::new(exe.clone())?;

    crate::memory::session::begin_planned_restart();
    // Плановый рестарт (JS-мост): panel скрыта, ORB жив, main не показываем.
    if let Some(app) = crate::orb_native::try_app_handle() {
        crate::window_ctl::keep_orb_only_during_restart(&app);
    }
    crate::orb_native::detach_follow_without_cleanup();
    clear_connection_flags();
    let _ = bump_client_gen();
    // clear_connection_flags сбрасывает IS_RESTARTING — вернём флаг.
    crate::memory::session::begin_planned_restart();

    let outcome = (|| -> Result<NwConnectResult, String> {
        install_hook(&workdir.display().to_string())?;
        IS_HOOK_INSTALLED.store(true, Ordering::SeqCst);

        relauncher.kill_all_same_exe_pub();
        thread::sleep(Duration::from_millis(500));
        relauncher.spawn_plain_pub()?;
        thread::sleep(Duration::from_millis(1000));

        let hook_pid = wait_new_pid(&exe, Duration::from_secs(8));
        if !wait_hook(Duration::from_secs(8)) {
            return Err(format!(
                "После перезапуска мост :{ORB_HOOK_PORT} не ответил"
            ));
        }
        crate::session_cleanup::set_current_target(
            hook_pid,
            Some(&exe.display().to_string()),
            Some(&workdir.display().to_string()),
        );
        if let Some(p) = hook_pid {
            rebind_session_and_orb(&exe, p, had_orb);
        }
        mark_connected(true);
        Ok(NwConnectResult {
            ok: true,
            mode: "hook".into(),
            port: ORB_HOOK_PORT,
            pid: hook_pid,
            exe: Some(exe.display().to_string()),
            workdir: Some(workdir.display().to_string()),
            title: None,
            url: None,
            message: format!("Мост установлен · :{ORB_HOOK_PORT}"),
            needs_restart: false,
        })
    })();

    crate::memory::session::end_planned_restart();
    if outcome.is_err() {
        clear_connection_flags();
        IS_HOOK_INSTALLED.store(false, Ordering::SeqCst);
    }
    outcome
}

/// ResetToInitialState: флаги + инвалидация клиентов (новый gen).
pub fn reset_connection_state() {
    crate::memory::session::end_planned_restart();
    IS_CONNECTED.store(false, Ordering::SeqCst);
    IS_HOOK_INSTALLED.store(false, Ordering::SeqCst);
    let _ = bump_client_gen();
}

#[tauri::command]
pub fn nw_install_hook(app_folder: String) -> Result<NwHookStatus, String> {
    install_hook(&app_folder)
}

#[tauri::command]
pub fn nw_uninstall_hook(app_folder: String) -> Result<NwHookStatus, String> {
    uninstall_hook(&app_folder)
}

#[tauri::command]
pub async fn nw_get_variables() -> Result<Vec<NwVar>, String> {
    tauri::async_runtime::spawn_blocking(get_variables)
        .await
        .map_err(|e| format!("join: {e}"))?
}

#[tauri::command]
pub async fn nw_set_variable(path: String, value: Value) -> Result<NwVar, String> {
    tauri::async_runtime::spawn_blocking(move || set_variable(&path, value))
        .await
        .map_err(|e| format!("join: {e}"))?
}

#[tauri::command]
pub fn nw_hook_ping() -> bool {
    ping_alive()
}

#[tauri::command]
pub async fn nw_connect(
    pid: Option<u32>,
    exe_path: Option<String>,
    prefer_foreground: Option<bool>,
    known_port: Option<u16>,
) -> Result<NwConnectResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        // false: не подменять целевой PID окном YOFU при клике Connect
        connect_async(
            pid,
            exe_path.as_deref(),
            prefer_foreground.unwrap_or(false),
            known_port.filter(|&p| p > 0),
        )
    })
    .await
    .map_err(|e| format!("join: {e}"))?
}

#[tauri::command]
pub async fn nw_activate_cdp(
    pid: Option<u32>,
    exe_path: Option<String>,
    prefer_foreground: Option<bool>,
) -> Result<NwConnectResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        activate_cdp_restart(pid, exe_path.as_deref(), prefer_foreground.unwrap_or(false))
    })
    .await
    .map_err(|e| format!("join: {e}"))?
}

#[tauri::command]
pub async fn nw_activate_live(
    pid: Option<u32>,
    exe_path: Option<String>,
    prefer_foreground: Option<bool>,
) -> Result<NwConnectResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        activate_live_restart(pid, exe_path.as_deref(), prefer_foreground.unwrap_or(false))
    })
    .await
    .map_err(|e| format!("join: {e}"))?
}
