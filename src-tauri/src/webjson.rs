//! Web / JSON Inspector: detect Chromium shells → CDP → JS state parsers + save fallback.
//! Все тяжёлые операции ограничены таймаутами, лимитами обхода диска и mutex.

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use tungstenite::{client::IntoClientRequest, Message};
use url::Url;

const SCOUT_JS: &str = include_str!("../resources/web_scout.js");
const MAX_SAVE_HITS: usize = 40;
const MAX_SAVE_BYTES: u64 = 2_000_000;
const MAX_WALK_ENTRIES: usize = 400;
const MAX_WALK_MS: u64 = 1500;

fn op_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

/// Не даём двум тяжёлым командам убить UI/диск одновременно.
fn with_op_lock<T>(f: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    let _guard = op_lock()
        .try_lock_for(Duration::from_secs(45))
        .ok_or_else(|| "Предыдущая Web/JSON операция ещё идёт — подождите.".to_string())?;
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_else(|_| {
        Err("Внутренняя ошибка Web/JSON (поймана). Операция отменена.".into())
    })
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WebCandidate {
    pub root: String,
    pub kind: String,
    pub signals: Vec<String>,
    pub pid: Option<u32>,
    pub exe: Option<String>,
    pub title: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WebDetect {
    pub found: bool,
    pub root: Option<String>,
    pub kind: Option<String>,
    pub message: String,
    pub cdp_alive: bool,
    pub cdp_port: Option<u16>,
    pub candidates: Vec<WebCandidate>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WebVar {
    pub name: String,
    pub value: Value,
    pub kind: String,
    pub engine: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WebConnectResult {
    pub ok: bool,
    pub port: u16,
    pub title: Option<String>,
    pub url: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WebSaveHit {
    pub path: String,
    pub label: String,
    pub bytes: u64,
}

fn value_kind(v: &Value) -> &'static str {
    match v {
        Value::Null => "null",
        Value::Bool(_) => "bool",
        Value::Number(n) if n.is_i64() || n.is_u64() => "int",
        Value::Number(_) => "float",
        Value::String(_) => "str",
        _ => "other",
    }
}

fn push_signal(signals: &mut Vec<String>, label: &str, ok: bool) {
    if ok {
        signals.push(label.into());
    }
}

fn exists_file(root: &Path, rel: &str) -> bool {
    root.join(rel).is_file()
}

fn exists_dir(root: &Path, rel: &str) -> bool {
    root.join(rel).is_dir()
}

/// Детектор веб-движка по папке дистрибутива.
pub fn classify_web_root(root: &Path) -> Option<(String, Vec<String>)> {
    let mut signals = Vec::new();
    push_signal(&mut signals, "nw.dll", exists_file(root, "nw.dll"));
    push_signal(&mut signals, "nw_elf.dll", exists_file(root, "nw_elf.dll"));
    push_signal(
        &mut signals,
        "resources/app.asar",
        exists_file(root, "resources/app.asar"),
    );
    push_signal(
        &mut signals,
        "resources/electron.asar",
        exists_file(root, "resources/electron.asar"),
    );
    push_signal(&mut signals, "package.json", exists_file(root, "package.json"));
    push_signal(&mut signals, "www/", exists_dir(root, "www"));
    push_signal(&mut signals, "js/rpg_core.js", exists_file(root, "js/rpg_core.js"));
    push_signal(
        &mut signals,
        "js/rmmz_core.js",
        exists_file(root, "js/rmmz_core.js"),
    );
    push_signal(
        &mut signals,
        "data/System.json",
        exists_file(root, "data/System.json"),
    );
    push_signal(&mut signals, "index.html", exists_file(root, "index.html"));
    push_signal(&mut signals, "www/index.html", exists_file(root, "www/index.html"));

    if signals.is_empty() {
        let data = root.join("data");
        if data.is_dir() {
            if let Ok(rd) = fs::read_dir(&data) {
                let json_n = rd
                    .filter_map(|e| e.ok())
                    .filter(|e| {
                        e.path()
                            .extension()
                            .and_then(|x| x.to_str())
                            .map(|x| x.eq_ignore_ascii_case("json"))
                            .unwrap_or(false)
                    })
                    .take(3)
                    .count();
                if json_n >= 2 {
                    signals.push("data/*.json".into());
                }
            }
        }
    }

    if signals.is_empty() {
        return None;
    }

    let kind = if signals
        .iter()
        .any(|s| s.contains("rpg_core") || s.contains("rmmz") || s.contains("System.json"))
    {
        "rpgmaker-web"
    } else if signals.iter().any(|s| s.contains("nw.")) {
        "nwjs"
    } else if signals.iter().any(|s| s.contains("asar") || s.contains("electron")) {
        "electron"
    } else if signals.iter().any(|s| s.contains("www")) {
        "html5-www"
    } else {
        "web-json"
    };

    Some((kind.into(), signals))
}

fn find_web_root(start: &Path) -> Option<PathBuf> {
    let mut cur = if start.is_file() {
        start.parent().map(|p| p.to_path_buf())
    } else {
        Some(start.to_path_buf())
    };
    for _ in 0..8 {
        let dir = cur?;
        if classify_web_root(&dir).is_some() {
            return Some(dir);
        }
        cur = dir.parent().map(|p| p.to_path_buf());
    }
    None
}

fn pick_main_exe(root: &Path) -> Option<PathBuf> {
    let Ok(rd) = fs::read_dir(root) else {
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
    if exes.is_empty() {
        return None;
    }
    // предпочитаем не uninstall / crashpad
    exes.sort_by_key(|p| {
        let n = p
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let bad = n.contains("uninstall")
            || n.contains("crash")
            || n.contains("update")
            || n.contains("unitycrash");
        (bad, n)
    });
    exes.into_iter().next()
}

fn scan_running_web() -> Vec<WebCandidate> {
    let mut map: BTreeMap<String, WebCandidate> = BTreeMap::new();
    let Ok(procs) = crate::process::list_processes() else {
        return Vec::new();
    };
    let fg = crate::process::foreground_target();
    let fg_pid = fg.as_ref().map(|t| t.pid);
    let mut checked = 0usize;
    for p in procs {
        // не раздуваем detect: только процессы с окном или известными именами
        let name_l = p.name.to_ascii_lowercase();
        let interesting = p.has_window
            || name_l.contains("nw")
            || name_l.contains("electron")
            || name_l.ends_with(".exe");
        if !interesting {
            continue;
        }
        checked += 1;
        if checked > 250 {
            break;
        }
        let Some(path) = p.path.filter(|s| !s.is_empty()) else {
            continue;
        };
        if crate::process::is_blacklisted_path(&path) {
            continue;
        }
        let pb = PathBuf::from(&path);
        let Some(root) = find_web_root(&pb) else {
            continue;
        };
        // корень тоже не из blacklist (NVIDIA App и т.п.)
        if crate::process::is_blacklisted_path(&root.display().to_string()) {
            continue;
        }
        let Some((kind, signals)) = classify_web_root(&root) else {
            continue;
        };
        let key = root.display().to_string().to_ascii_lowercase();
        map.entry(key)
            .and_modify(|c| {
                if c.pid.is_none() || Some(p.pid) == fg_pid {
                    c.pid = Some(p.pid);
                    c.exe = Some(path.clone());
                    c.title = p.title.clone().or(c.title.clone());
                }
                if c.title.is_none() {
                    c.title = p.title.clone();
                }
            })
            .or_insert(WebCandidate {
                root: root.display().to_string(),
                kind,
                signals,
                pid: Some(p.pid),
                exe: Some(path),
                title: p.title,
            });
    }
    let mut list: Vec<_> = map.into_values().collect();
    // Приоритет: окно переднего плана → есть title → остальное
    list.sort_by(|a, b| {
        let a_fg = fg_pid.is_some() && a.pid == fg_pid;
        let b_fg = fg_pid.is_some() && b.pid == fg_pid;
        b_fg
            .cmp(&a_fg)
            .then(b.title.is_some().cmp(&a.title.is_some()))
            .then(a.root.to_ascii_lowercase().cmp(&b.root.to_ascii_lowercase()))
    });
    list
}

fn port_open_quick(port: u16) -> bool {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        crate::cdp_auto::port_alive(port)
    }))
    .unwrap_or(false)
}

fn probe_cdp_port(port: u16) -> bool {
    if !port_open_quick(port) {
        return false;
    }
    cdp_list_targets(port).map(|t| !t.is_empty()).unwrap_or(false)
}

/// Единый порт: explicit → _currentCdpPort → FindListeningPortsByProcess /json/version.
fn resolve_cdp_port(explicit: Option<u16>, pid: Option<u32>, exe: Option<&str>) -> Option<u16> {
    if let Some(p) = explicit.filter(|&p| p > 0) {
        if crate::cdp_auto::cdp_endpoint_alive(p) || probe_cdp_port(p) {
            return Some(p);
        }
    }
    if let Some(p) = crate::session_cleanup::current_cdp_port() {
        if crate::cdp_auto::cdp_endpoint_alive(p) || probe_cdp_port(p) {
            return Some(p);
        }
    }
    let workdir = exe.and_then(|e| PathBuf::from(e).parent().map(|p| p.to_path_buf()));
    crate::process::find_cdp_port_for_target(pid, exe, workdir.as_deref())
}

#[derive(Debug, Deserialize)]
struct CdpTarget {
    #[serde(default)]
    title: String,
    #[serde(default)]
    url: String,
    #[serde(default)]
    #[serde(rename = "type")]
    typ: String,
    #[serde(default, rename = "webSocketDebuggerUrl")]
    web_socket_debugger_url: String,
}

fn cdp_list_targets(port: u16) -> Result<Vec<CdpTarget>, String> {
    let run = || -> Result<Vec<CdpTarget>, String> {
        // dual-stack 127.0.0.1/::1 (не ureq только на IPv4)
        let body = crate::cdp_auto::cdp_json_list_body(port).ok_or_else(|| {
            format!("CDP /json/list на :{port}: нет ответа (127.0.0.1/::1)")
        })?;
        if body.trim() == "[]" || body.trim() == "[ ]" {
            return Ok(Vec::new());
        }
        serde_json::from_str(&body).map_err(|e| format!("CDP JSON: {e}"))
    };
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(run))
        .unwrap_or_else(|_| Err("CDP HTTP: сбой при чтении /json".into()))
}

pub fn cdp_page_meta(port: u16) -> Result<(Option<String>, Option<String>), String> {
    let (_, t) = pick_page_ws(port)?;
    Ok((Some(t.title), Some(t.url)))
}

fn pick_page_ws(port: u16) -> Result<(String, CdpTarget), String> {
    let list = cdp_list_targets(port)?;
    let page = list
        .into_iter()
        .find(|t| {
            !t.web_socket_debugger_url.is_empty()
                && (t.typ == "page"
                    || t.typ == "app"
                    || t.typ.is_empty()
                    || t.url.starts_with("file:")
                    || t.url.starts_with("chrome-extension:")
                    || t.url.starts_with("http"))
        })
        .or_else(|| {
            cdp_list_targets(port)
                .ok()
                .and_then(|l| l.into_iter().find(|t| !t.web_socket_debugger_url.is_empty()))
        })
        .ok_or_else(|| format!("На :{port} нет цели с webSocketDebuggerUrl"))?;
    Ok((page.web_socket_debugger_url.clone(), page))
}

fn cdp_evaluate(port: u16, expression: &str) -> Result<Value, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| cdp_evaluate_inner(port, expression)))
        .unwrap_or_else(|_| Err("CDP: сбой соединения (окно закрыто/зависло)".into()))
}

fn cdp_evaluate_inner(port: u16, expression: &str) -> Result<Value, String> {
    if expression.len() > 400_000 {
        return Err("Слишком большой JS для evaluate".into());
    }
    let (ws_url, _target) = match pick_page_ws(port) {
        Ok(v) => v,
        Err(e) => return Err(e),
    };
    // localhost → 127.0.0.1 в URL для handshake Host; TCP — dual-stack.
    let ws_url = crate::cdp_auto::normalize_cdp_ws_url(&ws_url);
    let url = match Url::parse(&ws_url) {
        Ok(u) => u,
        Err(e) => return Err(format!("WS url: {e}")),
    };
    let port_u = url.port().unwrap_or(port);
    let stream = match crate::cdp_auto::connect_cdp_tcp(port_u) {
        Ok(s) => s,
        Err(e) => return Err(format!("TCP к CDP loopback:{port_u}: {e}")),
    };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(8)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(3)));

    let req = match ws_url.as_str().into_client_request() {
        Ok(r) => r,
        Err(e) => return Err(format!("WS request: {e}")),
    };

    // 4 МБ буфер — большие ответы scout без падения
    let mut config = tungstenite::protocol::WebSocketConfig::default();
    config.max_message_size = Some(4 * 1024 * 1024);
    config.max_frame_size = Some(4 * 1024 * 1024);

    let (mut socket, _resp) =
        match tungstenite::client::client_with_config(req, stream, Some(config)) {
            Ok(v) => v,
            Err(e) => return Err(format!("WS handshake: {e}")),
        };

    let id = 1u64;
    // returnByValue только для уже отфильтрованного лёгкого JSON из scout-скрипта
    let msg = json!({
        "id": id,
        "method": "Runtime.evaluate",
        "params": {
            "expression": expression,
            "returnByValue": true,
            "awaitPromise": false,
            "userGesture": true,
            "timeout": 6000,
        }
    });
    if let Err(e) = socket.send(Message::Text(msg.to_string())) {
        let _ = socket.close(None);
        return Err(format!("WS send: {e}"));
    }

    let deadline = Instant::now() + Duration::from_secs(8);
    while Instant::now() < deadline {
        let msg = match socket.read() {
            Ok(m) => m,
            Err(e) => {
                let _ = socket.close(None);
                return Err(format!("WS read: {e}"));
            }
        };
        let text = match msg {
            Message::Text(t) => t,
            Message::Ping(p) => {
                let _ = socket.send(Message::Pong(p));
                continue;
            }
            Message::Close(_) => break,
            _ => continue,
        };
        let v: Value = match serde_json::from_str(&text) {
            Ok(x) => x,
            Err(e) => {
                let _ = socket.close(None);
                return Err(format!("WS JSON: {e}"));
            }
        };
        if v.get("id").and_then(|x| x.as_u64()) != Some(id) {
            continue;
        }
        if let Some(err) = v.get("error") {
            let _ = socket.close(None);
            return Err(format!("CDP error: {err}"));
        }
        let result = match v.pointer("/result/result").cloned() {
            Some(r) => r,
            None => {
                let _ = socket.close(None);
                return Err("Нет result".into());
            }
        };
        if result.get("subtype").and_then(|x| x.as_str()) == Some("error") {
            let desc = result
                .get("description")
                .or_else(|| result.get("value"))
                .cloned()
                .unwrap_or(Value::String("JS error".into()));
            let _ = socket.close(None);
            return Err(format!("JS: {desc}"));
        }
        let _ = socket.close(None);
        if let Some(val) = result.get("value") {
            return Ok(val.clone());
        }
        return Ok(result);
    }
    let _ = socket.close(None);
    Err("CDP: таймаут ответа Runtime.evaluate".into())
}

fn js_string_literal(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into())
}

fn build_set_expression(name: &str, value: &Value) -> Result<String, String> {
    let lit = serde_json::to_string(value).map_err(|e| e.to_string())?;

    if name == "party.gold" {
        return Ok(format!(
            "(function(){{ if(!$gameParty) throw 'no $gameParty'; $gameParty._gold = {lit}; return ($gameParty.gold?$gameParty.gold():$gameParty._gold); }})()"
        ));
    }

    if let Some(cap) = name.strip_prefix("var[") {
        if let Some(end) = cap.find(']') {
            let idx: i64 = cap[..end].parse().map_err(|_| "bad var index")?;
            return Ok(format!(
                "(function(){{ $gameVariables.setValue({idx}, {lit}); return $gameVariables.value({idx}); }})()"
            ));
        }
    }

    if let Some(cap) = name.strip_prefix("switch[") {
        if let Some(end) = cap.find(']') {
            let idx: i64 = cap[..end].parse().map_err(|_| "bad switch index")?;
            return Ok(format!(
                "(function(){{ $gameSwitches.setValue({idx}, !!{lit}); return $gameSwitches.value({idx}); }})()"
            ));
        }
    }

    if let Some(rest) = name.strip_prefix("actor[") {
        if let Some(end) = rest.find(']') {
            let idx: usize = rest[..end].parse().map_err(|_| "bad actor index")?;
            let field = rest[end + 1..].trim_start_matches('.');
            let prop = match field {
                "hp" => "_hp",
                "mp" => "_mp",
                "level" => "_level",
                _ => return Err(format!("Неизвестное поле актёра: {field}")),
            };
            return Ok(format!(
                "(function(){{ var id=$gameParty._actors[{idx}]; var a=$gameActors.actor(id); a.{prop}={lit}; return a.{prop}; }})()"
            ));
        }
    }

    if let Some(path) = name.strip_prefix("State.") {
        let parts: Vec<&str> = path.split('.').collect();
        if parts.is_empty() {
            return Err("пустой State путь".into());
        }
        let mut expr = String::from("var o=State;");
        for (i, p) in parts.iter().enumerate() {
            if i + 1 == parts.len() {
                expr.push_str(&format!(
                    " o[{}] = {lit}; return o[{}];",
                    js_string_literal(p),
                    js_string_literal(p)
                ));
            } else {
                expr.push_str(&format!(
                    " o = o[{}]; if(!o) throw 'missing';",
                    js_string_literal(p)
                ));
            }
        }
        return Ok(format!("(function(){{ {expr} }})()"));
    }

    if let Some(key) = name.strip_prefix("localStorage.") {
        if let Some((store_key, field)) = key.split_once('.') {
            return Ok(format!(
                "(function(){{ var k={}; var raw=localStorage.getItem(k); var o={{}}; try{{o=JSON.parse(raw||'{{}}');}}catch(e){{o={{}};}} o[{}]={lit}; localStorage.setItem(k, JSON.stringify(o)); return o[{}]; }})()",
                js_string_literal(store_key),
                js_string_literal(field),
                js_string_literal(field)
            ));
        }
        return Ok(format!(
            "(function(){{ localStorage.setItem({}, String({lit})); return localStorage.getItem({}); }})()",
            js_string_literal(key),
            js_string_literal(key)
        ));
    }

    if let Some(path) = name.strip_prefix("window.") {
        let parts: Vec<&str> = path.split('.').collect();
        if parts.len() == 1 {
            return Ok(format!(
                "(function(){{ window[{}] = {lit}; return window[{}]; }})()",
                js_string_literal(parts[0]),
                js_string_literal(parts[0])
            ));
        }
        if parts.len() == 2 {
            return Ok(format!(
                "(function(){{ window[{}][{}] = {lit}; return window[{}][{}]; }})()",
                js_string_literal(parts[0]),
                js_string_literal(parts[1]),
                js_string_literal(parts[0]),
                js_string_literal(parts[1])
            ));
        }
    }

    if name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '$')
        && name.len() < 120
    {
        return Ok(format!("(function(){{ {name} = {lit}; return {name}; }})()"));
    }

    Err(format!("Не умею писать путь: {name}"))
}

fn package_name(root: &Path) -> Option<String> {
    let raw = fs::read_to_string(root.join("package.json")).ok()?;
    let v: Value = serde_json::from_str(&raw).ok()?;
    v.get("name")
        .and_then(|x| x.as_str())
        .map(|s| s.to_string())
}

#[tauri::command]
pub fn web_detect(pid: Option<u32>, path_hint: Option<String>) -> Result<WebDetect, String> {
    with_op_lock(|| {
        let mut candidates = scan_running_web();
        let fg = crate::process::foreground_target();

        // Без ручного path_hint — приоритет активного окна игры
        let effective_pid = pid
            .filter(|&p| {
                crate::process::exe_path_for_pid(p)
                    .ok()
                    .is_some_and(|e| !crate::process::is_blacklisted_path(&e))
            })
            .or_else(|| fg.as_ref().map(|t| t.pid));

        if let Some(hint) = path_hint.filter(|s| !s.is_empty()) {
            if !crate::process::is_blacklisted_path(&hint) {
                let start = PathBuf::from(&hint);
                if let Some(root) = find_web_root(&start).or_else(|| {
                    if classify_web_root(&start).is_some() {
                        Some(start.clone())
                    } else {
                        None
                    }
                }) {
                    if !crate::process::is_blacklisted_path(&root.display().to_string()) {
                        if let Some((kind, signals)) = classify_web_root(&root) {
                            let key = root.display().to_string().to_ascii_lowercase();
                            if let Some(pos) = candidates
                                .iter()
                                .position(|c| c.root.eq_ignore_ascii_case(&key))
                            {
                                candidates.swap(0, pos);
                            } else {
                                candidates.insert(
                                    0,
                                    WebCandidate {
                                        root: root.display().to_string(),
                                        kind,
                                        signals,
                                        pid: effective_pid,
                                        exe: pick_main_exe(&root)
                                            .map(|p| p.display().to_string())
                                            .or(Some(hint)),
                                        title: fg.as_ref().map(|t| t.title.clone()),
                                    },
                                );
                            }
                        }
                    }
                }
            }
        }

        if let Some(pid) = effective_pid {
            if let Ok(exe) = crate::process::exe_path_for_pid(pid) {
                if !crate::process::is_blacklisted_path(&exe) {
                    if let Some(root) = find_web_root(Path::new(&exe)) {
                        if !crate::process::is_blacklisted_path(&root.display().to_string()) {
                            if let Some((kind, signals)) = classify_web_root(&root) {
                                let key = root.display().to_string();
                                if let Some(pos) = candidates
                                    .iter()
                                    .position(|c| c.root.eq_ignore_ascii_case(&key))
                                {
                                    candidates[pos].pid = Some(pid);
                                    candidates[pos].exe = Some(exe.clone());
                                    if candidates[pos].title.is_none() {
                                        candidates[pos].title = fg.as_ref().map(|t| t.title.clone());
                                    }
                                    candidates.swap(0, pos);
                                } else {
                                    candidates.insert(
                                        0,
                                        WebCandidate {
                                            root: root.display().to_string(),
                                            kind,
                                            signals,
                                            pid: Some(pid),
                                            exe: Some(exe),
                                            title: fg.as_ref().map(|t| t.title.clone()),
                                        },
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }

        if let Some(c) = candidates.first() {
            crate::cdp_auto::on_web_app_seen(
                c.exe.as_deref().map(Path::new),
                Some(Path::new(&c.root)),
                c.title.as_deref().or(Some(c.kind.as_str())),
            );
        }

        let Some(primary) = candidates.first().cloned() else {
            let cdp_port = resolve_cdp_port(None, effective_pid, None);
            let cdp_alive = cdp_port.is_some();
            return Ok(WebDetect {
                found: cdp_alive,
                root: None,
                kind: None,
                message: if cdp_alive {
                    format!(
                        "CDP уже слушает :{} — жмите Connect.",
                        cdp_port.unwrap()
                    )
                } else {
                    "Веб-движок не найден. Укажите папку игры или запустите NW.js/Electron/RPG Maker."
                        .into()
                },
                cdp_alive,
                cdp_port,
                candidates,
            });
        };

        let workdir = PathBuf::from(&primary.root);
        let cdp_port = resolve_cdp_port(None, primary.pid, primary.exe.as_deref()).or_else(|| {
            crate::process::find_cdp_port_for_target(
                primary.pid,
                primary.exe.as_deref(),
                Some(workdir.as_path()),
            )
        });
        let cdp_alive = cdp_port.is_some();
        let listen = primary
            .pid
            .map(crate::process::find_listening_ports_by_process)
            .unwrap_or_default();

        let message = if cdp_alive {
            format!(
                "Найден {} · CDP :{} жив — Connect",
                primary.kind,
                cdp_port.unwrap()
            )
        } else {
            format!(
                "Найден {} ({}). LISTEN по PID: [{}]. Connect найдёт CDP или выделит свободный порт.",
                primary.kind,
                primary.signals.join(", "),
                listen
                    .iter()
                    .map(|p| p.to_string())
                    .collect::<Vec<_>>()
                    .join(",")
            )
        };

        Ok(WebDetect {
            found: true,
            root: Some(primary.root),
            kind: Some(primary.kind),
            message,
            cdp_alive,
            cdp_port,
            candidates,
        })
    })
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebRelaunchRequest {
    pub exe: Option<String>,
    pub root: Option<String>,
    pub pid: Option<u32>,
    pub port: Option<u16>,
}

#[tauri::command]
pub fn web_relaunch_with_cdp(request: WebRelaunchRequest) -> Result<WebConnectResult, String> {
    with_op_lock(|| {
        let root = request
            .root
            .as_ref()
            .map(PathBuf::from)
            .or_else(|| {
                request
                    .exe
                    .as_ref()
                    .and_then(|e| find_web_root(Path::new(e)))
            })
            .or_else(|| {
                request
                    .pid
                    .and_then(|p| crate::process::exe_path_for_pid(p).ok())
                    .and_then(|e| find_web_root(Path::new(&e)))
            });

        let exe = request
            .exe
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                request
                    .pid
                    .and_then(|p| crate::process::exe_path_for_pid(p).ok().map(PathBuf::from))
            })
            .or_else(|| root.as_ref().and_then(|r| pick_main_exe(r)))
            .ok_or_else(|| "Нет пути к .exe".to_string())?;

        let result = crate::cdp_auto::relaunch_exe(&exe);
        let (title, url) = if result.ok {
            pick_page_ws(result.port)
                .map(|(_, t)| (Some(t.title), Some(t.url)))
                .unwrap_or((None, None))
        } else {
            (None, None)
        };

        Ok(WebConnectResult {
            ok: result.ok,
            port: result.port,
            title,
            url,
            message: result.message,
        })
    })
}

#[tauri::command]
pub fn web_cdp_connect(port: Option<u16>) -> Result<WebConnectResult, String> {
    with_op_lock(|| {
        let pid = crate::session_cleanup::current_pid();
        let exe = crate::session_cleanup::current_process_path();
        let port = resolve_cdp_port(port, pid, exe.as_deref()).ok_or_else(|| {
            "CDP не найден. Connect: FindListeningPortsByProcess → /json/version.".to_string()
        })?;
        let (_ws, target) = pick_page_ws(port)?;
        Ok(WebConnectResult {
            ok: true,
            port,
            title: Some(target.title),
            url: Some(target.url),
            message: format!("CDP подключён к :{port}"),
        })
    })
}

#[tauri::command]
pub fn web_scout(port: Option<u16>) -> Result<Vec<WebVar>, String> {
    with_op_lock(|| {
        let pid = crate::session_cleanup::current_pid();
        let exe = crate::session_cleanup::current_process_path();
        let port = resolve_cdp_port(port, pid, exe.as_deref()).ok_or_else(|| {
            format!(
                "CDP не найден (_currentCdpPort / LISTEN по PID). Connect → Scout."
            )
        })?;
        let expr = format!("({SCOUT_JS})");
        let raw = cdp_evaluate(port, &expr)?;
        let engine = raw
            .get("engine")
            .and_then(|v| v.as_str())
            .unwrap_or("generic")
            .to_string();

        // новый формат: { engine, list: [{name,value,kind}, ...] }
        if let Some(arr) = raw.get("list").and_then(|v| v.as_array()) {
            let mut out = Vec::with_capacity(arr.len().min(1000));
            for item in arr.iter().take(1000) {
                let name = item
                    .get("name")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .to_string();
                if name.is_empty() {
                    continue;
                }
                let value = item.get("value").cloned().unwrap_or(Value::Null);
                let kind = item
                    .get("kind")
                    .and_then(|x| x.as_str())
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| value_kind(&value).into());
                out.push(WebVar {
                    name,
                    value,
                    kind,
                    engine: engine.clone(),
                });
            }
            return Ok(out);
        }

        // совместимость со старым { vars: {..} }
        let vars = raw
            .get("vars")
            .and_then(|v| v.as_object())
            .ok_or_else(|| "Scout не вернул list/vars".to_string())?;
        let mut map: BTreeMap<String, Value> = BTreeMap::new();
        for (k, v) in vars.iter().take(1000) {
            map.insert(k.clone(), v.clone());
        }
        Ok(map
            .into_iter()
            .map(|(name, value)| WebVar {
                kind: value_kind(&value).into(),
                engine: engine.clone(),
                name,
                value,
            })
            .collect())
    })
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebSetRequest {
    pub name: String,
    pub value: Value,
    pub port: Option<u16>,
}

#[tauri::command]
pub fn web_set_var(request: WebSetRequest) -> Result<WebVar, String> {
    with_op_lock(|| {
        if request.name.len() > 240 {
            return Err("Слишком длинное имя".into());
        }
        let pid = crate::session_cleanup::current_pid();
        let exe = crate::session_cleanup::current_process_path();
        let port = resolve_cdp_port(request.port, pid, exe.as_deref()).ok_or("CDP не найден")?;
        let expr = build_set_expression(&request.name, &request.value)?;
        let value = cdp_evaluate(port, &expr)?;
        Ok(WebVar {
            kind: value_kind(&value).into(),
            engine: "live".into(),
            name: request.name,
            value,
        })
    })
}

struct WalkBudget {
    started: Instant,
    entries: usize,
}

impl WalkBudget {
    fn new() -> Self {
        Self {
            started: Instant::now(),
            entries: 0,
        }
    }
    fn ok(&mut self) -> bool {
        self.entries += 1;
        self.entries <= MAX_WALK_ENTRIES && self.started.elapsed() < Duration::from_millis(MAX_WALK_MS)
    }
}

fn is_save_name(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    matches!(
        n.as_str(),
        "save" | "saves" | "storage" | "local storage" | "indexeddb"
    ) || n.contains("save")
}

fn walk_save_dir(dir: &Path, out: &mut Vec<WebSaveHit>, depth: usize, budget: &mut WalkBudget) {
    if depth > 2 || out.len() >= MAX_SAVE_HITS || !budget.ok() {
        return;
    }
    if !dir.is_dir() {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    for e in rd.filter_map(|x| x.ok()) {
        if out.len() >= MAX_SAVE_HITS || !budget.ok() {
            return;
        }
        let p = e.path();
        if p.is_dir() {
            let name = p
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            // не лезем в гигантские деревья
            if matches!(
                name.as_str(),
                "node_modules"
                    | ".git"
                    | "cache"
                    | "gpuCache"
                    | "code cache"
                    | "shader_cache"
                    | "dictionaries"
                    | "blob_storage"
            ) {
                continue;
            }
            if depth == 0 || is_save_name(&name) {
                walk_save_dir(&p, out, depth + 1, budget);
            }
            continue;
        }
        let ext = p
            .extension()
            .and_then(|x| x.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if !matches!(ext.as_str(), "json" | "rpgsave" | "save") {
            continue;
        }
        let meta = fs::metadata(&p).ok();
        let bytes = meta.map(|m| m.len()).unwrap_or(0);
        if bytes == 0 || bytes > MAX_SAVE_BYTES {
            continue;
        }
        out.push(WebSaveHit {
            label: p
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "save".into()),
            path: p.display().to_string(),
            bytes,
        });
    }
}

fn safe_appdata_targets(game_root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Some(name) = package_name(game_root) else {
        return out;
    };
    // только узкая папка по имени из package.json — НИКОГДА весь AppData
    if let Some(local) = dirs::data_local_dir() {
        out.push(local.join(&name));
        out.push(local.join(format!("{name}-updater")));
    }
    if let Some(roaming) = dirs::data_dir() {
        out.push(roaming.join(&name));
    }
    out.into_iter().filter(|p| p.is_dir()).collect()
}

#[tauri::command]
pub fn web_find_saves(root: Option<String>, pid: Option<u32>) -> Result<Vec<WebSaveHit>, String> {
    with_op_lock(|| {
        let mut game_roots: BTreeSet<PathBuf> = BTreeSet::new();
        if let Some(r) = root.filter(|s| !s.is_empty()) {
            let p = PathBuf::from(&r);
            if let Some(wr) = find_web_root(&p) {
                game_roots.insert(wr);
            } else if p.is_dir() {
                game_roots.insert(p);
            }
        }
        if let Some(pid) = pid {
            if let Ok(exe) = crate::process::exe_path_for_pid(pid) {
                if let Some(r) = find_web_root(Path::new(&exe)) {
                    game_roots.insert(r);
                }
            }
        }

        if game_roots.is_empty() {
            return Err(
                "Сначала укажите папку игры или подключите процесс — полный диск не сканируем."
                    .into(),
            );
        }

        let mut out = Vec::new();
        let mut budget = WalkBudget::new();

        for r in &game_roots {
            // только безопасные подпапки
            for rel in ["save", "saves", "www/save", "www/saves", "data"] {
                walk_save_dir(&r.join(rel), &mut out, 0, &mut budget);
            }
            // корень игры, depth<=1, только save-подобные имена
            walk_save_dir(r, &mut out, 0, &mut budget);

            for extra in safe_appdata_targets(r) {
                walk_save_dir(&extra, &mut out, 0, &mut budget);
            }
        }

        out.sort_by(|a, b| a.label.to_lowercase().cmp(&b.label.to_lowercase()));
        out.dedup_by(|a, b| a.path.eq_ignore_ascii_case(&b.path));
        Ok(out.into_iter().take(MAX_SAVE_HITS).collect())
    })
}

#[tauri::command]
pub fn web_read_save_json(path: String) -> Result<Value, String> {
    with_op_lock(|| {
        let p = PathBuf::from(&path);
        if !p.is_file() {
            return Err("Файл не найден".into());
        }
        let meta = fs::metadata(&p).map_err(|e| e.to_string())?;
        if meta.len() > MAX_SAVE_BYTES {
            return Err(format!(
                "Файл слишком большой ({} KB) — лимит {} KB",
                meta.len() / 1024,
                MAX_SAVE_BYTES / 1024
            ));
        }
        let bytes = fs::read(&p).map_err(|e| format!("Чтение: {e}"))?;
        if let Ok(v) = serde_json::from_slice::<Value>(&bytes) {
            return Ok(v);
        }
        let text = String::from_utf8_lossy(&bytes);
        let trimmed = text.trim();
        if trimmed.len() > MAX_SAVE_BYTES as usize {
            return Err("Текст сейва слишком большой".into());
        }
        if let Ok(v) = serde_json::from_str::<Value>(trimmed) {
            return Ok(v);
        }
        if trimmed.len() < 50_000 {
            if let Ok(decoded) =
                base64::Engine::decode(&base64::engine::general_purpose::STANDARD, trimmed)
            {
                if decoded.len() as u64 <= MAX_SAVE_BYTES {
                    if let Ok(v) = serde_json::from_slice::<Value>(&decoded) {
                        return Ok(v);
                    }
                    if let Ok(s) = String::from_utf8(decoded) {
                        if let Ok(v) = serde_json::from_str::<Value>(s.trim()) {
                            return Ok(v);
                        }
                    }
                }
            }
        }
        Err("Файл не JSON (для сжатого .rpgsave используйте CDP Scout)".into())
    })
}

#[tauri::command]
pub fn web_write_save_json(path: String, value: Value) -> Result<(), String> {
    with_op_lock(|| {
        let text = serde_json::to_string_pretty(&value).map_err(|e| e.to_string())?;
        if text.len() > MAX_SAVE_BYTES as usize {
            return Err("Слишком большой JSON для записи".into());
        }
        let tmp = format!("{path}.yofu.tmp");
        fs::write(&tmp, &text).map_err(|e| format!("Запись tmp: {e}"))?;
        fs::rename(&tmp, &path).map_err(|e| {
            let _ = fs::remove_file(&tmp);
            format!("Замена файла: {e}")
        })?;
        Ok(())
    })
}
