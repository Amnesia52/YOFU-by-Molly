use serde::Serialize;
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use windows::core::PWSTR;
use windows::Win32::Foundation::{CloseHandle, BOOL, HWND, MAX_PATH};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows::Win32::System::Diagnostics::Debug::ReadProcessMemory;
use windows::Win32::System::Threading::{
    GetExitCodeProcess, OpenProcess, QueryFullProcessImageNameW, PROCESS_BASIC_INFORMATION,
    PROCESS_QUERY_INFORMATION, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_VM_READ,
};
use windows::Wdk::System::Threading::{NtQueryInformationProcess, ProcessBasicInformation};

/// Win32 STILL_ACTIVE
const STILL_ACTIVE: u32 = 259;
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetForegroundWindow, GetWindow, GetWindowRect, GetWindowTextW,
    GetWindowThreadProcessId, IsWindowVisible, GW_OWNER,
};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessInfo {
    pub pid: u32,
    pub name: String,
    pub exe: Option<String>,
    pub path: Option<String>,
    pub title: Option<String>,
    pub memory_mb: f64,
    pub has_window: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ForegroundTarget {
    pub pid: u32,
    pub path: String,
    pub title: String,
}

/// Системные / оверлейные Chromium-процессы (NVIDIA ShadowPlay, Discord, браузеры, Steam client…).
pub fn is_blacklisted_path(path: &str) -> bool {
    let n = path.replace('/', "\\").to_ascii_lowercase();
    if n.is_empty() {
        return true;
    }

    // Windows
    if n.starts_with(r"c:\windows\") || n.contains(r"\windows\system32\") || n.contains(r"\windows\syswow64\") {
        return true;
    }

    // Overlay / browsers / launchers
    const NEEDLES: &[&str] = &[
        r"\nvidia corporation\",
        r"\nvidia\",
        r"\discord\",
        r"\overwolf\",
        r"\google\chrome\",
        r"\microsoft\edge\",
        r"\yandex\",
        r"\yandexbrowser\",
        r"\brave software\",
        r"\opera\",
        r"\vivaldi\",
        r"\cursor\",
        r"\yofu\",
    ];
    for needle in NEEDLES {
        if n.contains(needle) {
            return true;
        }
    }

    // Корень Steam, но не игры в steamapps\common\
    if n.contains(r"\steam\") || n.contains(r"\steamapps\") {
        if n.contains(r"\steamapps\common\") {
            return false;
        }
        return true;
    }

    // Типичные имена оверлеев, даже если путь необычный
    let file = n.rsplit('\\').next().unwrap_or("");
    matches!(
        file,
        "nvidia share.exe"
            | "nvidia app.exe"
            | "nvcontainer.exe"
            | "nvsphelper64.exe"
            | "nvsphelper.exe"
            | "discord.exe"
            | "overwolf.exe"
            | "chrome.exe"
            | "msedge.exe"
            | "browser.exe"
            | "steam.exe"
            | "steamwebhelper.exe"
            | "gameoverlayui.exe"
            | "gameoverlayui64.exe"
    )
}

/// Активное окно переднего плана → PID + exe (только с видимым заголовком).
pub fn foreground_target() -> Option<ForegroundTarget> {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_invalid() || !IsWindowVisible(hwnd).as_bool() {
            return None;
        }
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 || pid == std::process::id() {
            return None;
        }

        let mut buf = [0u16; 512];
        let len = GetWindowTextW(hwnd, &mut buf);
        if len <= 0 {
            return None;
        }
        let title = String::from_utf16_lossy(&buf[..len as usize]);
        if title.trim().is_empty() {
            return None;
        }

        let path = exe_path_for_pid(pid).ok()?;
        if is_blacklisted_path(&path) {
            return None;
        }

        Some(ForegroundTarget { pid, path, title })
    }
}

#[tauri::command]
pub fn get_foreground_target() -> Option<ForegroundTarget> {
    foreground_target()
}

#[derive(Default)]
struct EnumState {
    best: HashMap<u32, (HWND, i32, String)>,
}

unsafe extern "system" fn enum_windows_proc(hwnd: HWND, lparam: windows::Win32::Foundation::LPARAM) -> BOOL {
    let state = &mut *(lparam.0 as *mut EnumState);
    if !IsWindowVisible(hwnd).as_bool() {
        return BOOL(1);
    }
    // предпочитаем top-level окна
    if let Ok(owner) = GetWindow(hwnd, GW_OWNER) {
        if !owner.is_invalid() {
            return BOOL(1);
        }
    }
    let mut pid: u32 = 0;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    if pid == 0 {
        return BOOL(1);
    }

    let mut rect = windows::Win32::Foundation::RECT::default();
    if GetWindowRect(hwnd, &mut rect).is_err() {
        return BOOL(1);
    }
    let area = (rect.right - rect.left).saturating_mul(rect.bottom - rect.top);
    if area < 200 * 150 {
        return BOOL(1);
    }

    let mut buf = [0u16; 256];
    let len = GetWindowTextW(hwnd, &mut buf);
    let title = if len > 0 {
        String::from_utf16_lossy(&buf[..len as usize])
    } else {
        String::new()
    };

    let entry = state.best.entry(pid).or_insert((hwnd, 0, String::new()));
    if area > entry.1 || (area == entry.1 && title.len() > entry.2.len()) {
        *entry = (hwnd, area, title);
    }
    BOOL(1)
}

fn window_titles() -> HashMap<u32, String> {
    let mut state = EnumState::default();
    unsafe {
        let _ = EnumWindows(
            Some(enum_windows_proc),
            windows::Win32::Foundation::LPARAM(&mut state as *mut _ as isize),
        );
    }
    state
        .best
        .into_iter()
        .map(|(pid, (_hwnd, _area, title))| (pid, title))
        .filter(|(_, t)| !t.is_empty())
        .collect()
}

fn process_path(pid: u32) -> Option<String> {
    exe_path_for_pid(pid).ok()
}

/// Полный путь к exe процесса (для Ren'Py detect и т.п.).
pub fn exe_path_for_pid(pid: u32) -> Result<String, String> {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid)
            .map_err(|e| format!("OpenProcess({pid}): {e}"))?;
        let mut buf = [0u16; MAX_PATH as usize];
        let mut size = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(handle, Default::default(), PWSTR(buf.as_mut_ptr()), &mut size);
        let _ = CloseHandle(handle);
        if ok.is_err() || size == 0 {
            return Err(format!("Нет пути для PID {pid}"));
        }
        Ok(String::from_utf16_lossy(&buf[..size as usize]))
    }
}

/// Из CommandLine: `--remote-debugging-port=(\d+)` или форма с пробелом.
pub fn parse_remote_debugging_port(cmdline: &str) -> Option<u16> {
    let lower = cmdline.to_ascii_lowercase();
    for key in ["--remote-debugging-port=", "--remote-debugging-port "] {
        if let Some(idx) = lower.find(key) {
            let rest = &cmdline[idx + key.len()..];
            let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
            if let Ok(p) = digits.parse::<u16>() {
                if p > 0 {
                    return Some(p);
                }
            }
        }
    }
    None
}

/// Карта parent → children (один снимок Toolhelp).
fn process_parent_map() -> HashMap<u32, Vec<u32>> {
    let mut map: HashMap<u32, Vec<u32>> = HashMap::new();
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    let Ok(snapshot) = snapshot else {
        return map;
    };
    let mut entry = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    unsafe {
        if Process32FirstW(snapshot, &mut entry).is_ok() {
            loop {
                let pid = entry.th32ProcessID;
                let ppid = entry.th32ParentProcessID;
                if pid != 0 && ppid != 0 {
                    map.entry(ppid).or_default().push(pid);
                }
                if Process32NextW(snapshot, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snapshot);
    }
    map
}

/// Прямые дочерние PID.
pub fn child_process_ids(parent_pid: u32) -> Vec<u32> {
    process_parent_map()
        .remove(&parent_pid)
        .unwrap_or_default()
}

/// Корень + все потомки (BFS).
pub fn descendant_tree(root: u32) -> Vec<u32> {
    if root == 0 {
        return Vec::new();
    }
    let map = process_parent_map();
    let mut out = vec![root];
    let mut i = 0;
    while i < out.len() {
        let p = out[i];
        if let Some(kids) = map.get(&p) {
            for &c in kids {
                if !out.contains(&c) {
                    out.push(c);
                }
            }
        }
        i += 1;
        if out.len() > 512 {
            break;
        }
    }
    out
}

fn norm_dir(path: &str) -> String {
    path.replace('/', "\\")
        .trim_end_matches('\\')
        .to_ascii_lowercase()
}

fn read_devtools_active_port_file(f: &std::path::Path) -> Option<u16> {
    let raw = std::fs::read_to_string(f).ok()?;
    let line = raw.lines().next()?.trim();
    let p: u16 = line.parse().ok()?;
    if p > 0 {
        Some(p)
    } else {
        None
    }
}

/// DevToolsActivePort (Chromium/NW): первая строка = порт. Ищем в профиле, не только в корне игры.
pub fn port_from_devtools_active_port(workdir: &std::path::Path) -> Option<u16> {
    let mut dirs: Vec<PathBuf> = vec![workdir.to_path_buf()];
    if let Some(parent) = workdir.parent() {
        dirs.push(parent.to_path_buf());
    }
    for sub in [
        "User Data",
        "user-data",
        "userdata",
        ".config",
        "Default",
        "Chromium",
        "NWJS",
        "nwjs",
    ] {
        dirs.push(workdir.join(sub));
    }

    // Имя папки/игры → %LOCALAPPDATA%\<name>
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let local = PathBuf::from(local);
        dirs.push(local.clone());
        if let Some(name) = workdir.file_name() {
            dirs.push(local.join(name));
        }
    }

    for dir in &dirs {
        let f = dir.join("DevToolsActivePort");
        if let Some(p) = read_devtools_active_port_file(&f) {
            return Some(p);
        }
    }

    // Обход workdir на глубину ≤3 (профиль NW часто вложен)
    fn walk(dir: &std::path::Path, depth: u32) -> Option<u16> {
        if depth == 0 {
            return None;
        }
        let f = dir.join("DevToolsActivePort");
        if let Some(p) = read_devtools_active_port_file(&f) {
            return Some(p);
        }
        let rd = std::fs::read_dir(dir).ok()?;
        for e in rd.flatten().take(80) {
            let p = e.path();
            if p.is_dir() {
                if let Some(port) = walk(&p, depth - 1) {
                    return Some(port);
                }
            }
        }
        None
    }
    walk(workdir, 3)
}

/// Порт из package.json → chromium-args (NW.js часто не дублирует флаг в CommandLine лаунчера).
pub fn port_from_package_json(workdir: &std::path::Path) -> Option<u16> {
    for pkg in [
        workdir.join("package.json"),
        workdir.join("www").join("package.json"),
        workdir
            .parent()
            .map(|p| p.join("package.json"))
            .unwrap_or_default(),
    ] {
        if !pkg.is_file() {
            continue;
        }
        let Ok(raw) = std::fs::read_to_string(&pkg) else {
            continue;
        };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) else {
            continue;
        };
        let args = v
            .get("chromium-args")
            .and_then(|x| x.as_str())
            .unwrap_or("");
        if let Some(p) = parse_remote_debugging_port(args) {
            return Some(p);
        }
    }
    None
}

/// Собирает PID дерева игры: root + потомки + всё из папки workdir/exe.
pub fn collect_game_pids(
    root_pid: Option<u32>,
    exe: Option<&str>,
    workdir: Option<&std::path::Path>,
) -> Vec<u32> {
    let mut pids: Vec<u32> = Vec::new();
    let mut add_tree = |pid: u32| {
        for d in descendant_tree(pid) {
            if !pids.contains(&d) {
                pids.push(d);
            }
        }
    };

    if let Some(pid) = root_pid.filter(|&p| p != 0 && process_alive(p)) {
        add_tree(pid);
    }

    let mut dirs: Vec<String> = Vec::new();
    if let Some(dir) = workdir {
        dirs.push(norm_dir(&dir.display().to_string()));
    }
    if let Some(exe) = exe.map(str::trim).filter(|s| !s.is_empty()) {
        let pb = PathBuf::from(exe);
        if pb.is_file() {
            for pid in pids_for_exe_path(exe) {
                add_tree(pid);
            }
            if let Some(dir) = pb.parent() {
                dirs.push(norm_dir(&dir.display().to_string()));
            }
        } else if pb.is_dir() {
            dirs.push(norm_dir(&pb.display().to_string()));
            // типичные .exe в корне NW/RPGM
            if let Ok(rd) = std::fs::read_dir(&pb) {
                for e in rd.flatten() {
                    let p = e.path();
                    if p.extension()
                        .and_then(|x| x.to_str())
                        .map(|x| x.eq_ignore_ascii_case("exe"))
                        .unwrap_or(false)
                    {
                        for pid in pids_for_exe_path(&p.display().to_string()) {
                            add_tree(pid);
                        }
                    }
                }
            }
        }
    }

    for dir_key in dirs {
        if dir_key.is_empty() {
            continue;
        }
        for pid in pids_under_dir(&dir_key) {
            add_tree(pid);
        }
    }
    pids
}

/// Все LISTEN (port, pid) на IPv4 loopback/any — без фильтра диапазона.
pub fn loopback_listen_rows() -> Vec<(u16, u32)> {
    let mut out: Vec<(u16, u32)> = Vec::new();
    #[cfg(windows)]
    {
        use windows::Win32::NetworkManagement::IpHelper::{
            GetExtendedTcpTable, MIB_TCPROW_OWNER_PID, MIB_TCPTABLE_OWNER_PID,
            TCP_TABLE_OWNER_PID_ALL, TCP_TABLE_OWNER_PID_LISTENER,
        };
        use windows::Win32::Networking::WinSock::AF_INET;

        // MIB_TCP_STATE_LISTEN = 2
        const LISTEN: u32 = 2;

        unsafe fn read_table(class: windows::Win32::NetworkManagement::IpHelper::TCP_TABLE_CLASS) -> Vec<u8> {
            let mut size = 0u32;
            let _ = GetExtendedTcpTable(None, &mut size, false, AF_INET.0 as u32, class, 0);
            if size == 0 || size > 32 * 1024 * 1024 {
                return Vec::new();
            }
            let mut buf = vec![0u8; size as usize];
            // таблица могла вырасти — один retry
            for _ in 0..2 {
                size = buf.len() as u32;
                let status = GetExtendedTcpTable(
                    Some(buf.as_mut_ptr() as *mut _),
                    &mut size,
                    false,
                    AF_INET.0 as u32,
                    class,
                    0,
                );
                if status == 0 {
                    buf.truncate(size as usize);
                    return buf;
                }
                if size as usize > buf.len() {
                    buf.resize(size as usize, 0);
                } else {
                    break;
                }
            }
            Vec::new()
        }

        unsafe {
            for (buf, filter_listen) in [
                (read_table(TCP_TABLE_OWNER_PID_LISTENER), false),
                (read_table(TCP_TABLE_OWNER_PID_ALL), true),
            ] {
                if buf.len() < std::mem::size_of::<MIB_TCPTABLE_OWNER_PID>() {
                    continue;
                }
                let table = &*(buf.as_ptr() as *const MIB_TCPTABLE_OWNER_PID);
                let n = table.dwNumEntries as usize;
                let rows_ptr = std::ptr::addr_of!(table.table) as *const MIB_TCPROW_OWNER_PID;
                for i in 0..n {
                    let row = *rows_ptr.add(i);
                    if filter_listen && row.dwState != LISTEN {
                        continue;
                    }
                    let port = u16::from_be((row.dwLocalPort & 0xFFFF) as u16);
                    let addr = row.dwLocalAddr;
                    // 0.0.0.0 / 127.0.0.1
                    let is_local = addr == 0 || addr == 0x0100_007F;
                    if !is_local || port == 0 {
                        continue;
                    }
                    if !out.iter().any(|(p, pid)| *p == port && *pid == row.dwOwningPid) {
                        out.push((port, row.dwOwningPid));
                    }
                }
                // не break: LISTENER + ALL дополняют друг друга
            }
        }
    }
    out.sort_unstable_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
    out
}

/// Слушающие TCP-порты процессов (CDP часто виден здесь даже когда PEB/cmdline пусты).
pub fn listening_ports_for_pids(pids: &[u32]) -> Vec<u16> {
    if pids.is_empty() {
        return Vec::new();
    }
    let set: HashSet<u32> = pids.iter().copied().collect();
    let mut ports = Vec::new();
    for (port, pid) in loopback_listen_rows() {
        if set.contains(&pid) && !ports.contains(&port) {
            ports.push(port);
        }
    }
    ports.sort_unstable();
    ports
}

/// FindListeningPortsByProcess: LISTEN TCP порты mainPid + все дочерние (nwjs и т.п.).
pub fn find_listening_ports_by_process(main_pid: u32) -> Vec<u16> {
    if main_pid == 0 || !process_alive(main_pid) {
        return Vec::new();
    }
    let pids = descendant_tree(main_pid);
    listening_ports_for_pids(&pids)
}

/// Авто-поиск CDP: LISTEN порты дерева PID → GET /json/version|/json/list.
pub fn find_cdp_port_by_process(main_pid: u32) -> Option<u16> {
    let ports = find_listening_ports_by_process(main_pid);
    eprintln!(
        "[YOFU CDP] FindListeningPortsByProcess({main_pid}) → [{}]",
        ports
            .iter()
            .map(|p| p.to_string())
            .collect::<Vec<_>>()
            .join(",")
    );
    for port in ports {
        if crate::cdp_auto::cdp_endpoint_alive(port) {
            return Some(port);
        }
    }
    None
}

/// Любой loopback LISTEN с /json (быстрый probe — иначе скан съест всё ожидание).
pub fn find_any_loopback_cdp_port() -> Option<u16> {
    let ports = localhost_listening_ports_from(1024);
    eprintln!(
        "[YOFU CDP] loopback LISTEN scan → [{}]",
        ports
            .iter()
            .take(40)
            .map(|p| p.to_string())
            .collect::<Vec<_>>()
            .join(",")
    );
    for port in ports {
        let p = crate::cdp_auto::probe_cdp_quick(port);
        if p.has_ws || p.version_ok || p.list_ok {
            eprintln!("[YOFU CDP] loopback CDP hit :{port} · {}", p.detail);
            return Some(port);
        }
    }
    None
}

/// То же по дереву игры (PID + exe + workdir), без захардкоженных портов.
pub fn find_cdp_port_for_target(
    root_pid: Option<u32>,
    exe: Option<&str>,
    workdir: Option<&std::path::Path>,
) -> Option<u16> {
    if let Some(pid) = root_pid.filter(|&p| p != 0) {
        if let Some(p) = find_cdp_port_by_process(pid) {
            return Some(p);
        }
    }
    let pids = collect_game_pids(root_pid, exe, workdir);
    let ports = listening_ports_for_pids(&pids);
    let no_listen = ports.is_empty();
    eprintln!(
        "[YOFU CDP] target LISTEN → [{}] (pids={})",
        ports
            .iter()
            .map(|p| p.to_string())
            .collect::<Vec<_>>()
            .join(","),
        pids.len()
    );
    for port in &ports {
        if crate::cdp_auto::cdp_endpoint_alive(*port) {
            return Some(*port);
        }
    }
    // cmdline / DevToolsActivePort — подсказка, только если /json отвечает
    for pid in &pids {
        if let Ok(cmd) = command_line_for_pid(*pid) {
            if let Some(p) = parse_remote_debugging_port(&cmd).filter(|&x| x > 0) {
                if crate::cdp_auto::cdp_endpoint_alive(p) {
                    return Some(p);
                }
            }
        }
    }
    if let Some(dir) = workdir {
        if let Some(p) = port_from_devtools_active_port(dir) {
            if crate::cdp_auto::cdp_endpoint_alive(p) {
                return Some(p);
            }
        }
        if let Some(p) = port_from_package_json(dir) {
            if crate::cdp_auto::cdp_endpoint_alive(p) {
                return Some(p);
            }
        }
    }
    // Fallback только если у дерева игры нет LISTEN — иначе слишком долго на каждом тике
    if no_listen {
        return find_any_loopback_cdp_port();
    }
    None
}

/// Кандидаты без дефолтного 9222 (для логов / совместимости).
pub fn collect_cdp_port_candidates(
    root_pid: Option<u32>,
    exe: Option<&str>,
    workdir: Option<&std::path::Path>,
) -> Vec<u16> {
    let mut ports: Vec<u16> = Vec::new();
    let mut push = |p: u16| {
        if p > 0 && !ports.contains(&p) {
            ports.push(p);
        }
    };
    let pids = collect_game_pids(root_pid, exe, workdir);
    for pid in &pids {
        if let Ok(cmd) = command_line_for_pid(*pid) {
            if let Some(p) = parse_remote_debugging_port(&cmd) {
                push(p);
            }
        }
    }
    if let Some(dir) = workdir {
        if let Some(p) = port_from_package_json(dir) {
            push(p);
        }
        if let Some(p) = port_from_devtools_active_port(dir) {
            push(p);
        }
    }
    for p in listening_ports_for_pids(&pids) {
        push(p);
    }
    ports
}

pub fn find_live_cdp_port(
    root_pid: Option<u32>,
    exe: Option<&str>,
    workdir: Option<&std::path::Path>,
) -> Option<u16> {
    find_cdp_port_for_target(root_pid, exe, workdir)
}

/// LISTEN-порты 127.0.0.0/0 в диапазоне (для быстрого CDP-scan).
pub fn localhost_listening_ports(min: u16, max: u16) -> Vec<u16> {
    let mut ports = Vec::new();
    for (port, _) in loopback_listen_rows() {
        if port >= min && port <= max && !ports.contains(&port) {
            ports.push(port);
        }
    }
    ports.sort_unstable();
    ports
}

/// Все loopback LISTEN ≥ min (без верхней границы — ephemeral CDP).
pub fn localhost_listening_ports_from(min: u16) -> Vec<u16> {
    localhost_listening_ports(min, u16::MAX)
}

fn cdp_targets_match_dir(port: u16, dir_key: &str) -> bool {
    if dir_key.is_empty() {
        return false;
    }
    let body = crate::cdp_auto::cdp_json_list_body(port).unwrap_or_default();
    let lower = body.to_ascii_lowercase().replace('/', "\\");
    let key = dir_key.trim_start_matches("\\\\?\\");
    lower.contains(key)
}

/// CDP-порт из дерева PID (без дефолта).
pub fn discover_cdp_port(root_pid: u32) -> Option<u16> {
    find_cdp_port_by_process(root_pid)
}

/// То же по .exe / папке.
pub fn discover_cdp_port_for_exe(exe: &str) -> Option<u16> {
    let dir = PathBuf::from(exe);
    let workdir = dir.parent();
    find_cdp_port_for_target(None, Some(exe), workdir)
}

fn pids_under_dir(dir_key: &str) -> Vec<u32> {
    if dir_key.is_empty() {
        return Vec::new();
    }
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    let Ok(snapshot) = snapshot else {
        return Vec::new();
    };
    let mut entry = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut out = Vec::new();
    unsafe {
        if Process32FirstW(snapshot, &mut entry).is_ok() {
            loop {
                let pid = entry.th32ProcessID;
                if pid > 0 {
                    if let Ok(path) = exe_path_for_pid(pid) {
                        let parent = PathBuf::from(&path)
                            .parent()
                            .map(|p| norm_dir(&p.display().to_string()))
                            .unwrap_or_default();
                        if parent == *dir_key || parent.starts_with(&format!("{dir_key}\\")) {
                            out.push(pid);
                        }
                    }
                }
                if Process32NextW(snapshot, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snapshot);
    }
    out
}

/// Живые PID с тем же полным путём .exe.
pub fn pids_for_exe_path(exe: &str) -> Vec<u32> {
    let key = exe.replace('/', "\\").trim_end_matches('\\').to_ascii_lowercase();
    if key.is_empty() {
        return Vec::new();
    }
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    let Ok(snapshot) = snapshot else {
        return Vec::new();
    };
    let mut entry = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut out = Vec::new();
    unsafe {
        if Process32FirstW(snapshot, &mut entry).is_ok() {
            loop {
                let pid = entry.th32ProcessID;
                if pid > 0 {
                    if let Ok(path) = exe_path_for_pid(pid) {
                        let n = path.replace('/', "\\").trim_end_matches('\\').to_ascii_lowercase();
                        if n == key {
                            out.push(pid);
                        }
                    }
                }
                if Process32NextW(snapshot, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snapshot);
    }
    out
}

/// CommandLine: Win10+ ProcessCommandLineInformation → PEB x64 → WMI.
pub fn command_line_for_pid(pid: u32) -> Result<String, String> {
    if pid == 0 {
        return Err("pid=0".into());
    }
    if let Ok(s) = command_line_via_nt(pid) {
        if !s.trim().is_empty() {
            return Ok(s);
        }
    }
    if let Ok(s) = command_line_via_peb_x64(pid) {
        if !s.trim().is_empty() {
            return Ok(s);
        }
    }
    if let Ok(s) = command_line_via_wmic(pid) {
        if !s.trim().is_empty() {
            return Ok(s);
        }
    }
    Err(format!("CommandLine({pid}) недоступна"))
}

/// PROCESSINFOCLASS ProcessCommandLineInformation = 70 (Windows 10+).
fn command_line_via_nt(pid: u32) -> Result<String, String> {
    use windows::Wdk::System::Threading::PROCESSINFOCLASS;
    const PROCESS_COMMAND_LINE_INFORMATION: PROCESSINFOCLASS = PROCESSINFOCLASS(70);

    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid)
            .or_else(|_| OpenProcess(PROCESS_QUERY_INFORMATION, false, pid))
            .map_err(|e| format!("OpenProcess cmdline-nt({pid}): {e}"))?;

        let mut ret_len = 0u32;
        // размер узнаём первым вызовом
        let _ = NtQueryInformationProcess(
            handle,
            PROCESS_COMMAND_LINE_INFORMATION,
            std::ptr::null_mut(),
            0,
            &mut ret_len,
        );
        if ret_len == 0 || ret_len > 1_000_000 {
            let _ = CloseHandle(handle);
            return Err("ProcessCommandLineInformation: empty".into());
        }
        let mut buf = vec![0u8; ret_len as usize];
        let status = NtQueryInformationProcess(
            handle,
            PROCESS_COMMAND_LINE_INFORMATION,
            buf.as_mut_ptr() as *mut _,
            ret_len,
            &mut ret_len,
        );
        let _ = CloseHandle(handle);
        if status.is_err() {
            return Err(format!("ProcessCommandLineInformation({pid}) failed"));
        }

        // UNICODE_STRING в начале буфера; Buffer указывает внутрь того же буфера
        if buf.len() < 16 {
            return Err("cmdline buffer too small".into());
        }
        let length = u16::from_le_bytes([buf[0], buf[1]]) as usize;
        let buffer_ptr = usize::from_le_bytes(buf[8..16].try_into().unwrap_or([0; 8]));
        if length == 0 || length > 65_534 {
            return Err("cmdline length invalid".into());
        }
        let wchar_len = length / 2;
        // Buffer может быть абсолютным указателем на данные внутри нашего buf
        let base = buf.as_ptr() as usize;
        let offset = if buffer_ptr >= base && buffer_ptr < base + buf.len() {
            buffer_ptr - base
        } else if buffer_ptr < buf.len() {
            // иногда приходит как смещение
            buffer_ptr
        } else {
            // данные сразу после UNICODE_STRING (16 байт)
            16
        };
        if offset + length > buf.len() {
            return Err("cmdline out of bounds".into());
        }
        let mut wchars = Vec::with_capacity(wchar_len);
        for i in 0..wchar_len {
            let o = offset + i * 2;
            wchars.push(u16::from_le_bytes([buf[o], buf[o + 1]]));
        }
        Ok(String::from_utf16_lossy(&wchars))
    }
}

fn command_line_via_peb_x64(pid: u32) -> Result<String, String> {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, false, pid)
            .map_err(|e| format!("OpenProcess cmdline-peb({pid}): {e}"))?;

        let mut pbi = PROCESS_BASIC_INFORMATION::default();
        let mut ret_len = 0u32;
        let status = NtQueryInformationProcess(
            handle,
            ProcessBasicInformation,
            &mut pbi as *mut _ as *mut _,
            std::mem::size_of::<PROCESS_BASIC_INFORMATION>() as u32,
            &mut ret_len,
        );
        if status.is_err() || pbi.PebBaseAddress.is_null() {
            let _ = CloseHandle(handle);
            return Err(format!("NtQueryInformationProcess({pid}) failed"));
        }

        let mut process_params: usize = 0;
        let peb = pbi.PebBaseAddress as *const u8;
        let ok = ReadProcessMemory(
            handle,
            peb.add(0x20) as *const _,
            &mut process_params as *mut _ as *mut _,
            std::mem::size_of::<usize>(),
            None,
        );
        if ok.is_err() || process_params == 0 {
            let _ = CloseHandle(handle);
            return Err(format!("PEB ProcessParameters({pid})"));
        }

        #[repr(C)]
        struct UnicodeString {
            length: u16,
            max_length: u16,
            _pad: u32,
            buffer: usize,
        }
        let mut us = UnicodeString {
            length: 0,
            max_length: 0,
            _pad: 0,
            buffer: 0,
        };
        let ok = ReadProcessMemory(
            handle,
            (process_params + 0x70) as *const _,
            &mut us as *mut _ as *mut _,
            std::mem::size_of::<UnicodeString>(),
            None,
        );
        if ok.is_err() || us.buffer == 0 || us.length == 0 {
            let _ = CloseHandle(handle);
            return Err(format!("CommandLine UNICODE_STRING({pid})"));
        }

        let wchar_len = (us.length as usize) / 2;
        if wchar_len == 0 || wchar_len > 32_768 {
            let _ = CloseHandle(handle);
            return Err("CommandLine too long/empty".into());
        }
        let mut buf = vec![0u16; wchar_len];
        let ok = ReadProcessMemory(
            handle,
            us.buffer as *const _,
            buf.as_mut_ptr() as *mut _,
            us.length as usize,
            None,
        );
        let _ = CloseHandle(handle);
        if ok.is_err() {
            return Err(format!("ReadProcessMemory CommandLine({pid})"));
        }
        Ok(String::from_utf16_lossy(&buf))
    }
}

/// Запасной канал: wmic (работает и для Wow64, когда PEB-смещения неверны).
fn command_line_via_wmic(pid: u32) -> Result<String, String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let out = std::process::Command::new("wmic")
        .args([
            "process",
            "where",
            &format!("ProcessId={pid}"),
            "get",
            "CommandLine",
            "/value",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("wmic: {e}"))?;
    if !out.status.success() {
        return Err("wmic failed".into());
    }
    let text = String::from_utf8_lossy(&out.stdout);
    for line in text.lines() {
        let t = line.trim();
        if let Some(rest) = t
            .strip_prefix("CommandLine=")
            .or_else(|| t.strip_prefix("commandline="))
        {
            let s = rest.trim();
            if !s.is_empty() {
                return Ok(s.to_string());
            }
        }
    }
    Err("wmic empty CommandLine".into())
}

fn process_memory_mb(pid: u32) -> f64 {
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return 0.0;
        };
        let mut counters = PROCESS_MEMORY_COUNTERS::default();
        counters.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
        let ok = K32GetProcessMemoryInfo(handle, &mut counters, counters.cb);
        let _ = CloseHandle(handle);
        if ok.as_bool() {
            (counters.WorkingSetSize as f64 / (1024.0 * 1024.0) * 10.0).round() / 10.0
        } else {
            0.0
        }
    }
}

/// Список процессов Windows через Toolhelp — с полным путём и заголовком окна.
#[tauri::command]
pub fn list_processes() -> Result<Vec<ProcessInfo>, String> {
    let titles = window_titles();
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }
        .map_err(|e| format!("CreateToolhelp32Snapshot: {e}"))?;

    let mut entry = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };

    let mut seen = HashSet::new();
    let mut out = Vec::new();

    unsafe {
        if Process32FirstW(snapshot, &mut entry).is_err() {
            let _ = CloseHandle(snapshot);
            return Err("Process32FirstW failed".into());
        }
        loop {
            let pid = entry.th32ProcessID;
            if pid > 0 && seen.insert(pid) {
                let name = String::from_utf16_lossy(
                    &entry.szExeFile[..entry
                        .szExeFile
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(entry.szExeFile.len())],
                );
                if !name.is_empty() {
                    let path = process_path(pid);
                    if path.as_deref().is_some_and(is_blacklisted_path) {
                        // пропускаем системные / оверлейные Chromium (NVIDIA, Discord, браузеры…)
                    } else {
                    let title = titles.get(&pid).cloned();
                    let has_window = title.is_some();
                    out.push(ProcessInfo {
                        pid,
                        name: name.clone(),
                        exe: Some(name),
                        path,
                        title,
                        memory_mb: process_memory_mb(pid),
                        has_window,
                    });
                    }
                }
            }
            if Process32NextW(snapshot, &mut entry).is_err() {
                break;
            }
        }
        let _ = CloseHandle(snapshot);
    }

    // Сначала процессы с окнами и большим WS, потом остальные
    out.sort_by(|a, b| {
        b.has_window
            .cmp(&a.has_window)
            .then(b.memory_mb.partial_cmp(&a.memory_mb).unwrap_or(Ordering::Equal))
            .then(a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then(a.pid.cmp(&b.pid))
    });

    Ok(out)
}

/// Жив ли процесс (для авто-скрытия Orb).
pub fn process_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return false;
        };
        let mut code = 0u32;
        let ok = GetExitCodeProcess(handle, &mut code).is_ok();
        let _ = CloseHandle(handle);
        ok && code == STILL_ACTIVE
    }
}

/// HWND главного окна процесса.
pub fn find_process_hwnd(pid: u32) -> Result<HWND, String> {
    let mut state = EnumState::default();
    unsafe {
        let _ = EnumWindows(
            Some(enum_windows_proc),
            windows::Win32::Foundation::LPARAM(&mut state as *mut _ as isize),
        );
    }
    state
        .best
        .remove(&pid)
        .map(|(hwnd, _, _)| hwnd)
        .ok_or_else(|| format!("У PID {pid} нет видимого окна. Разверните игру не в exclusive fullscreen."))
}

/// Геометрия главного окна процесса — для оверлея Orb.
#[tauri::command]
pub fn get_process_window_rect(pid: u32) -> Result<WindowRectDto, String> {
    let hwnd = find_process_hwnd(pid)?;
    let mut rect = windows::Win32::Foundation::RECT::default();
    unsafe {
        GetWindowRect(hwnd, &mut rect).map_err(|e| format!("GetWindowRect: {e}"))?;
    }
    let mut buf = [0u16; 256];
    let len = unsafe { GetWindowTextW(hwnd, &mut buf) };
    let title = if len > 0 {
        String::from_utf16_lossy(&buf[..len as usize])
    } else {
        String::new()
    };
    Ok(WindowRectDto {
        pid,
        title,
        x: rect.left,
        y: rect.top,
        width: (rect.right - rect.left).max(1),
        height: (rect.bottom - rect.top).max(1),
    })
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowRectDto {
    pub pid: u32,
    pub title: String,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}
