//! Ren'Py bridge: inject orb_bridge.rpy → TCP 127.0.0.1:27391 → renpy.store

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const ORB_BRIDGE_PORT: u16 = 27391;
const BRIDGE_FILE: &str = "orb_bridge.rpy";

const BRIDGE_SOURCE: &str = include_str!("../resources/orb_bridge.rpy");

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RenpyCandidate {
    pub root: String,
    pub pid: Option<u32>,
    pub title: Option<String>,
    pub exe: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RenpyDetect {
    pub found: bool,
    pub root: Option<String>,
    pub game_dir: Option<String>,
    pub bridge_installed: bool,
    pub bridge_alive: bool,
    pub message: String,
    pub candidates: Vec<RenpyCandidate>,
    pub checked: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RenpyVar {
    pub name: String,
    pub value: Value,
    pub kind: String,
}

fn process_exe_path(pid: u32) -> Result<PathBuf, String> {
    crate::process::exe_path_for_pid(pid).map(PathBuf::from)
}

fn dir_exists_ci(parent: &Path, name: &str) -> bool {
    let direct = parent.join(name);
    if direct.is_dir() {
        return true;
    }
    let Ok(rd) = fs::read_dir(parent) else {
        return false;
    };
    let target = name.to_ascii_lowercase();
    rd.filter_map(|e| e.ok())
        .any(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false) && e.file_name().to_string_lossy().eq_ignore_ascii_case(&target))
}

fn join_ci(parent: &Path, name: &str) -> Option<PathBuf> {
    let direct = parent.join(name);
    if direct.exists() {
        return Some(direct);
    }
    let Ok(rd) = fs::read_dir(parent) else {
        return None;
    };
    let target = name.to_ascii_lowercase();
    rd.filter_map(|e| e.ok())
        .find(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(&target))
        .map(|e| e.path())
}

fn has_lib_python(root: &Path) -> bool {
    let Some(lib) = join_ci(root, "lib") else {
        return false;
    };
    if !lib.is_dir() {
        return false;
    }
    let Ok(rd) = fs::read_dir(&lib) else {
        return false;
    };
    rd.filter_map(|e| e.ok()).any(|e| {
        let n = e.file_name().to_string_lossy().to_ascii_lowercase();
        // py3-windows-x86_64, windows-x86_64, python2.7 …
        n.contains("windows") || n.starts_with("py2") || n.starts_with("py3") || n.starts_with("python")
    })
}

fn game_has_scripts(game: &Path) -> bool {
    let Ok(rd) = fs::read_dir(game) else {
        return false;
    };
    for e in rd.filter_map(|x| x.ok()).take(80) {
        let name = e.file_name().to_string_lossy().to_ascii_lowercase();
        if name.ends_with(".rpa")
            || name.ends_with(".rpy")
            || name.ends_with(".rpyc")
            || name.ends_with(".rpym")
            || name.ends_with(".rpymc")
            || name == "script_version.txt"
            || name == "script_version.rpy"
            || name == "script_version.rpyc"
        {
            return true;
        }
        if e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            // gui/, tl/, cache/ часто есть у VN
            if matches!(name.as_str(), "gui" | "tl" | "cache" | "saves" | "audio" | "images") {
                return true;
            }
        }
    }
    false
}

fn has_renpy_launcher_py(root: &Path) -> bool {
    let Ok(rd) = fs::read_dir(root) else {
        return false;
    };
    rd.filter_map(|e| e.ok()).any(|e| {
        let name = e.file_name().to_string_lossy().to_ascii_lowercase();
        name.ends_with(".py") && !name.starts_with('.')
    })
}

fn looks_like_renpy_log(root: &Path) -> bool {
    let Some(log) = join_ci(root, "log.txt") else {
        return false;
    };
    let Ok(text) = fs::read_to_string(&log) else {
        return false;
    };
    let head = text.chars().take(4000).collect::<String>().to_ascii_lowercase();
    head.contains("ren'py") || head.contains("renpy") || head.contains("bootstrap")
}

/// Корень дистрибутива: папка, куда кладём game/orb_bridge.rpy.
pub fn is_renpy_root(candidate: &Path) -> bool {
    let Some(game) = join_ci(candidate, "game") else {
        return false;
    };
    if !game.is_dir() {
        return false;
    }
    if dir_exists_ci(candidate, "renpy") {
        return true;
    }
    if has_lib_python(candidate) {
        return true;
    }
    if game_has_scripts(&game) {
        return true;
    }
    if has_renpy_launcher_py(candidate) && (looks_like_renpy_log(candidate) || has_lib_python(candidate)) {
        return true;
    }
    looks_like_renpy_log(candidate)
}

/// Ищем корень Ren'Py, поднимаясь от exe/папки вверх.
pub fn find_renpy_root(start: &Path) -> Option<PathBuf> {
    let mut cur = if start.is_file() {
        start.parent().map(|p| p.to_path_buf())
    } else {
        Some(start.to_path_buf())
    };
    let mut hops = 0;
    while let Some(dir) = cur {
        if is_renpy_root(&dir) {
            return Some(dir);
        }
        hops += 1;
        if hops > 8 {
            break;
        }
        cur = dir.parent().map(|p| p.to_path_buf());
    }
    None
}

fn game_dir(root: &Path) -> PathBuf {
    join_ci(root, "game").unwrap_or_else(|| root.join("game"))
}

fn bridge_path(root: &Path) -> PathBuf {
    game_dir(root).join(BRIDGE_FILE)
}

fn push_unique(checked: &mut Vec<String>, path: &Path) {
    let s = path.display().to_string();
    if !checked.iter().any(|x| x.eq_ignore_ascii_case(&s)) {
        checked.push(s);
    }
}

fn add_candidate(
    set: &mut BTreeMap<String, RenpyCandidate>,
    root: PathBuf,
    pid: Option<u32>,
    title: Option<String>,
    exe: Option<String>,
) {
    let key = root.display().to_string().to_ascii_lowercase();
    set.entry(key)
        .and_modify(|c| {
            if c.pid.is_none() {
                c.pid = pid;
            }
            if c.title.as_ref().map(|t| t.is_empty()).unwrap_or(true) {
                c.title = title.clone();
            }
            if c.exe.as_ref().map(|t| t.is_empty()).unwrap_or(true) {
                c.exe = exe.clone();
            }
        })
        .or_insert(RenpyCandidate {
            root: root.display().to_string(),
            pid,
            title,
            exe,
        });
}

fn scan_running_renpy(checked: &mut Vec<String>) -> Vec<RenpyCandidate> {
    let mut found: BTreeMap<String, RenpyCandidate> = BTreeMap::new();
    let Ok(procs) = crate::process::list_processes() else {
        return Vec::new();
    };
    let fg_pid = crate::process::foreground_target().map(|t| t.pid);
    for p in procs {
        let Some(path) = p.path.filter(|s| !s.is_empty()) else {
            continue;
        };
        if crate::process::is_blacklisted_path(&path) {
            continue;
        }
        let pb = PathBuf::from(&path);
        push_unique(checked, &pb);
        if let Some(root) = find_renpy_root(&pb) {
            add_candidate(
                &mut found,
                root,
                Some(p.pid),
                p.title,
                Some(path),
            );
        }
    }
    let mut list: Vec<_> = found.into_values().collect();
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

fn detect_status(root: &Path) -> (bool, bool, String) {
    let installed = bridge_path(root).is_file();
    let alive = tcp_request(serde_json::json!({"cmd": "ping"}))
        .ok()
        .and_then(|v| v.get("ok").and_then(|x| x.as_bool()))
        .unwrap_or(false);
    let message = if alive {
        "Bridge активен — можно читать renpy.store".into()
    } else if installed {
        "Bridge установлен в game/, но не отвечает. Полностью перезапустите игру.".into()
    } else {
        "Ren'Py найден. Нажмите «Установить bridge» и перезапустите игру.".into()
    };
    (installed, alive, message)
}

fn tcp_request(cmd: Value) -> Result<Value, String> {
    let mut stream = TcpStream::connect(("127.0.0.1", ORB_BRIDGE_PORT))
        .map_err(|e| format!("Нет связи с bridge (порт {ORB_BRIDGE_PORT}): {e}. Перезапустите игру после inject."))?;
    stream
        .set_read_timeout(Some(Duration::from_secs(3)))
        .ok();
    stream
        .set_write_timeout(Some(Duration::from_secs(3)))
        .ok();
    let line = serde_json::to_string(&cmd).map_err(|e| e.to_string())? + "\n";
    stream
        .write_all(line.as_bytes())
        .map_err(|e| format!("Запись в socket: {e}"))?;
    let mut reader = BufReader::new(stream);
    let mut resp = String::new();
    reader
        .read_line(&mut resp)
        .map_err(|e| format!("Ответ bridge: {e}"))?;
    serde_json::from_str(resp.trim()).map_err(|e| format!("JSON ответа: {e} ({resp})"))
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

#[tauri::command]
pub fn renpy_detect(pid: Option<u32>, path_hint: Option<String>) -> Result<RenpyDetect, String> {
    let mut checked = Vec::new();
    let mut roots: BTreeMap<String, RenpyCandidate> = BTreeMap::new();

    if let Some(hint) = path_hint.filter(|s| !s.is_empty()) {
        let p = PathBuf::from(&hint);
        push_unique(&mut checked, &p);
        if let Some(root) = find_renpy_root(&p) {
            add_candidate(&mut roots, root, pid, None, None);
        }
    }

    if let Some(pid) = pid {
        match process_exe_path(pid) {
            Ok(exe) => {
                push_unique(&mut checked, &exe);
                if let Some(root) = find_renpy_root(&exe) {
                    add_candidate(&mut roots, root, Some(pid), None, Some(exe.display().to_string()));
                }
            }
            Err(e) => checked.push(format!("PID {pid}: {e}")),
        }
    }

    // Всегда досканируем запущенные процессы — даже если сессия не подключена.
    for c in scan_running_renpy(&mut checked) {
        let key = c.root.to_ascii_lowercase();
        roots.entry(key).and_modify(|ex| {
            if ex.pid.is_none() {
                ex.pid = c.pid;
            }
            if ex.title.is_none() {
                ex.title = c.title.clone();
            }
            if ex.exe.is_none() {
                ex.exe = c.exe.clone();
            }
        }).or_insert(c);
    }

    let candidates: Vec<_> = roots.into_values().collect();

    let Some(primary) = candidates.first().cloned() else {
        let hint = if checked.is_empty() {
            "Нет пути процесса и нет path_hint.".to_string()
        } else {
            format!(
                "Проверено путей: {}. Ищите папку с game/ (+ renpy/ или lib/ или .rpa).",
                checked.len()
            )
        };
        return Ok(RenpyDetect {
            found: false,
            root: None,
            game_dir: None,
            bridge_installed: false,
            bridge_alive: false,
            message: format!(
                "Ren'Py не найден среди запущенных процессов. Запустите игру и нажмите «Найти», либо укажите папку вручную. ({hint})"
            ),
            candidates: Vec::new(),
            checked,
        });
    };

    let root = PathBuf::from(&primary.root);
    let gdir = game_dir(&root);
    let (installed, alive, message) = detect_status(&root);
    let extra = if candidates.len() > 1 {
        format!(" · найдено игр: {}", candidates.len())
    } else {
        String::new()
    };

    Ok(RenpyDetect {
        found: true,
        root: Some(primary.root.clone()),
        game_dir: Some(gdir.display().to_string()),
        bridge_installed: installed,
        bridge_alive: alive,
        message: message + &extra,
        candidates,
        checked,
    })
}

#[tauri::command]
pub fn renpy_inject_bridge(pid: Option<u32>, path_hint: Option<String>) -> Result<RenpyDetect, String> {
    let det = renpy_detect(pid, path_hint.clone())?;
    let root = path_hint
        .filter(|s| !s.is_empty())
        .and_then(|h| find_renpy_root(Path::new(&h)))
        .or_else(|| det.root.as_ref().map(PathBuf::from))
        .ok_or_else(|| "Сначала найдите папку Ren'Py игры".to_string())?;

    if !is_renpy_root(&root) {
        return Err(format!(
            "Папка не похожа на Ren'Py (нужен каталог game/): {}",
            root.display()
        ));
    }

    let gdir = game_dir(&root);
    fs::create_dir_all(&gdir).map_err(|e| format!("game/: {e}"))?;
    let dest = bridge_path(&root);
    fs::write(&dest, BRIDGE_SOURCE).map_err(|e| format!("Запись {BRIDGE_FILE}: {e}"))?;
    let _ = fs::write(
        gdir.join("yofu_orb_bridge.txt"),
        format!("port={ORB_BRIDGE_PORT}\nfile={BRIDGE_FILE}\n"),
    );
    let mut again = renpy_detect(pid, Some(root.display().to_string()))?;
    again.root = Some(root.display().to_string());
    again.game_dir = Some(gdir.display().to_string());
    again.bridge_installed = true;
    again.message = format!(
        "Записан {} — полностью закройте игру и запустите снова (один раз).",
        dest.display()
    );
    Ok(again)
}

#[tauri::command]
pub fn renpy_list_vars() -> Result<Vec<RenpyVar>, String> {
    let resp = tcp_request(serde_json::json!({"cmd": "list"}))?;
    if resp.get("ok").and_then(|v| v.as_bool()) != Some(true) {
        let err = resp
            .get("error")
            .and_then(|v| v.as_str())
            .unwrap_or("list failed");
        return Err(err.into());
    }
    let vars = resp
        .get("vars")
        .and_then(|v| v.as_object())
        .ok_or("Нет поля vars")?;
    let mut map: BTreeMap<String, Value> = BTreeMap::new();
    for (k, v) in vars {
        map.insert(k.clone(), v.clone());
    }
    Ok(map
        .into_iter()
        .map(|(name, value)| {
            let kind = value_kind(&value).to_string();
            RenpyVar { name, value, kind }
        })
        .collect())
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenpySetRequest {
    pub name: String,
    pub value: Value,
}

#[tauri::command]
pub fn renpy_set_var(request: RenpySetRequest) -> Result<RenpyVar, String> {
    let resp = tcp_request(serde_json::json!({
        "cmd": "set",
        "name": request.name,
        "value": request.value,
    }))?;
    if resp.get("ok").and_then(|v| v.as_bool()) != Some(true) {
        let err = resp
            .get("error")
            .and_then(|v| v.as_str())
            .unwrap_or("set failed");
        return Err(err.into());
    }
    let name = request.name;
    let value = resp.get("value").cloned().unwrap_or(request.value);
    Ok(RenpyVar {
        kind: value_kind(&value).into(),
        name,
        value,
    })
}

#[tauri::command]
pub fn renpy_ping() -> Result<bool, String> {
    let resp = tcp_request(serde_json::json!({"cmd": "ping"}))?;
    Ok(resp.get("ok").and_then(|v| v.as_bool()).unwrap_or(false))
}
