//! Авто-открытие CDP для NW.js / Electron / RPG Maker.

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use std::thread;
use std::time::{Duration, Instant};

/// Фиксированный CDP-порт для NW.js (один раз в package.json, дальше без рестарта).
pub const FIXED_CDP_PORT: u16 = 9222;
const PORT_FLAG: &str = "--remote-debugging-port=9222";
const ORIGIN_FLAG: &str = "--remote-allow-origins=*";
const STORE_NAME: &str = "cdp-watched.json";

fn remote_debugging_flag(port: u16) -> String {
    format!("--remote-debugging-port={port}")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchedApp {
    pub exe: String,
    pub workdir: String,
    #[serde(default)]
    pub name: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CdpRelaunchResult {
    pub ok: bool,
    pub port: u16,
    pub message: String,
}

/// Один пайплайн: package.json → kill all → spawn → wait port.
pub struct CdpRelauncher {
    exe: PathBuf,
    workdir: PathBuf,
}

impl CdpRelauncher {
    pub fn new(exe: PathBuf) -> Result<Self, String> {
        if !exe.is_file() {
            return Err(format!("EXE не найден: {}", exe.display()));
        }
        let workdir = exe
            .parent()
            .map(|p| p.to_path_buf())
            .ok_or_else(|| "Нет директории .exe".to_string())?;
        Ok(Self { exe, workdir })
    }

    pub fn run(&self) -> CdpRelaunchResult {
        self.run_with_wait(Duration::from_secs(6))
    }

    pub fn run_with_wait(&self, wait: Duration) -> CdpRelaunchResult {
        let port = FIXED_CDP_PORT;
        crate::session_cleanup::set_current_cdp_port(Some(port));
        let _ = self.patch_package_json(port);
        self.kill_all_same_exe();
        thread::sleep(Duration::from_millis(500));

        if let Err(e) = self.spawn_cdp(port) {
            return CdpRelaunchResult {
                ok: false,
                port,
                message: e,
            };
        }

        let (outcome, probe) = wait_cdp_ready(port, wait, 250);
        if matches!(
            outcome,
            CdpWaitOutcome::Ready | CdpWaitOutcome::HttpOnly
        ) {
            CdpRelaunchResult {
                ok: true,
                port,
                message: format!("OK · CDP :{port}"),
            }
        } else {
            CdpRelaunchResult {
                ok: false,
                port,
                message: format!(
                    "За {}с http://127.0.0.1:{port}/json/list не ответил ({})",
                    wait.as_secs().max(1),
                    probe.detail
                ),
            }
        }
    }

    pub fn workdir(&self) -> &Path {
        &self.workdir
    }

    pub fn kill_all_same_exe_pub(&self) {
        self.kill_all_same_exe();
    }

    pub fn patch_package_json_pub(&self) -> bool {
        self.patch_package_json(FIXED_CDP_PORT)
    }

    pub fn spawn_cdp_pub(&self) -> Result<(), String> {
        self.spawn_cdp(FIXED_CDP_PORT)
    }

    pub fn spawn_plain_pub(&self) -> Result<(), String> {
        self.spawn_plain()
    }

    /// package.json уже содержит CDP-флаги?
    pub fn package_has_cdp_flags(&self) -> bool {
        package_already_has_cdp(&self.workdir)
            || package_json_has_cdp(&self.workdir.join("package.json"))
            || package_json_has_cdp(&self.workdir.join("www").join("package.json"))
    }

    /// Гарантирует chromium-args с --remote-debugging-port=9222 навсегда.
    /// Ok(true)=только что записали; Ok(false)=уже было.
    pub fn ensure_cdp_in_package(&self) -> Result<bool, String> {
        let pkg = find_package_json_path(&self.workdir)
            .ok_or_else(|| format!("package.json не найден в {}", self.workdir.display()))?;
        self.patch_package_at(&pkg, FIXED_CDP_PORT)
            .ok_or_else(|| format!("Не удалось записать CDP-флаги в {}", pkg.display()))
    }

    /// 1. package.json → chromium-args навсегда (без отката при Disconnect)
    fn patch_package_json(&self, port: u16) -> bool {
        if let Some(pkg) = find_package_json_path(&self.workdir) {
            return self.patch_package_at(&pkg, port).unwrap_or(false);
        }
        false
    }

    /// None = ошибка записи; Some(false)=уже есть; Some(true)=дописали.
    fn patch_package_at(&self, pkg: &Path, port: u16) -> Option<bool> {
        if port == 0 || !pkg.is_file() {
            return None;
        }
        let Ok(raw) = fs::read_to_string(pkg) else {
            return None;
        };
        let Ok(mut v) = serde_json::from_str::<Value>(&raw) else {
            return None;
        };

        let existing = v
            .get("chromium-args")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();

        let port_flag = remote_debugging_flag(port);
        let has_port = existing
            .split_whitespace()
            .any(|a| a.starts_with("--remote-debugging-port="));
        let has_origin = existing
            .split_whitespace()
            .any(|a| a.starts_with("--remote-allow-origins="));
        // Уже есть любой remote-debugging-port + origins — считаем инициализированным
        if has_port && has_origin {
            return Some(false);
        }

        // Опциональный bak только для ручного отката; Disconnect его НЕ восстанавливает
        let bak = pkg
            .parent()
            .map(|p| p.join("package.json.bak"))
            .unwrap_or_else(|| pkg.with_extension("json.bak"));
        if !bak.exists() {
            let _ = fs::copy(pkg, &bak);
        }

        let mut parts: Vec<String> = existing
            .split_whitespace()
            .filter(|a| {
                !a.starts_with("--remote-debugging-port=")
                    && !a.starts_with("--remote-allow-origins=")
            })
            .map(|s| s.to_string())
            .collect();
        parts.push(if port == FIXED_CDP_PORT {
            PORT_FLAG.to_string()
        } else {
            port_flag
        });
        parts.push(ORIGIN_FLAG.to_string());
        v["chromium-args"] = json!(parts.join(" "));
        if let Ok(out) = serde_json::to_string_pretty(&v) {
            if fs::write(pkg, if out.ends_with('\n') { out } else { format!("{out}\n") }).is_ok() {
                return Some(true);
            }
        }
        None
    }

    /// 2. Убить все процессы с тем же именем .exe
    fn kill_all_same_exe(&self) {
        let want_name = self
            .exe
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let want_path = norm_path(&self.exe.display().to_string());
        if want_name.is_empty() {
            return;
        }

        let our = std::process::id();
        let Ok(procs) = crate::process::list_processes() else {
            return;
        };
        for p in procs {
            if p.pid == 0 || p.pid == our {
                continue;
            }
            let same_name = p.name.eq_ignore_ascii_case(&want_name)
                || p.exe
                    .as_deref()
                    .map(|e| e.eq_ignore_ascii_case(&want_name))
                    .unwrap_or(false);
            let same_path = p
                .path
                .as_deref()
                .map(|path| norm_path(path) == want_path)
                .unwrap_or(false);
            if same_name || same_path {
                let _ = terminate_pid(p.pid);
            }
        }
    }

    /// 3. Запуск с --remote-debugging-port={port}
    fn spawn_cdp(&self, port: u16) -> Result<(), String> {
        if port == 0 {
            return Err("CDP порт не задан".into());
        }
        Command::new(&self.exe)
            .current_dir(&self.workdir)
            .arg(remote_debugging_flag(port))
            .arg(ORIGIN_FLAG)
            .spawn()
            .map_err(|e| format!("Запуск {}: {e}", self.exe.display()))?;
        Ok(())
    }

    fn spawn_plain(&self) -> Result<(), String> {
        Command::new(&self.exe)
            .current_dir(&self.workdir)
            .spawn()
            .map_err(|e| format!("Запуск {}: {e}", self.exe.display()))?;
        Ok(())
    }
}

/// Порт текущей сессии (_currentCdpPort), без хардкода.
pub fn cdp_port() -> Option<u16> {
    crate::session_cleanup::current_cdp_port()
}

pub fn port_alive(port: u16) -> bool {
    tcp_connect_loopback(port).is_ok()
}

/// Публичный TCP к CDP loopback (127.0.0.1, иначе ::1) для WebSocket.
pub fn connect_cdp_tcp(port: u16) -> Result<TcpStream, String> {
    tcp_connect_loopback(port).map(|(s, _)| s)
}

pub fn wait_local_port(port: u16, wait: Duration) -> bool {
    let deadline = Instant::now() + wait;
    while Instant::now() < deadline {
        if port_alive(port) {
            return true;
        }
        thread::sleep(Duration::from_millis(250));
    }
    false
}

/// Всегда явный IPv4 `127.0.0.1` — никогда `localhost` (на Windows → ::1).
pub fn cdp_json_list_url(port: u16) -> String {
    format!("http://127.0.0.1:{port}/json/list")
}

pub fn cdp_json_version_url(port: u16) -> String {
    format!("http://127.0.0.1:{port}/json/version")
}

/// ws://localhost:… → ws://127.0.0.1:… перед WebSocket.
pub fn normalize_cdp_ws_url(ws: &str) -> String {
    ws.replace("ws://localhost", "ws://127.0.0.1")
        .replace("ws://[::1]", "ws://127.0.0.1")
        .replace("ws://::1", "ws://127.0.0.1")
}

pub fn http_get_ok(url: &str) -> bool {
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_millis(500))
        .timeout_read(Duration::from_millis(1500))
        .build();
    match agent.get(url).call() {
        Ok(resp) => (200..300).contains(&resp.status()),
        Err(_) => false,
    }
}

/// Снимок одного опроса CDP (для логов / UI — одно предложение).
#[derive(Debug, Clone)]
pub struct CdpProbe {
    pub tcp_ok: bool,
    pub version_ok: bool,
    pub list_ok: bool,
    pub list_empty: bool,
    pub has_ws: bool,
    /// Одно предложение: на чём оборвалась цепочка.
    pub detail: String,
}

/// Итог ожидания CDP (12 с / 300 мс).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CdpWaitOutcome {
    /// Есть webSocketDebuggerUrl — подключаемся.
    Ready,
    /// /json/version или /json/list отвечали (в т.ч. `[]`), цели не дождались — мост НЕ предлагаем.
    HttpOnly,
    /// За всё время молчали оба эндпоинта — можно предлагать JS-мост.
    Silent,
}

pub fn cdp_version_ok(port: u16) -> bool {
    probe_cdp(port).version_ok
}

pub fn cdp_list_ok(port: u16) -> bool {
    probe_cdp(port).list_ok
}

pub fn cdp_endpoint_alive(port: u16) -> bool {
    let p = probe_cdp(port);
    p.version_ok || p.list_ok
}

pub fn cdp_has_debugger_target(port: u16) -> bool {
    probe_cdp(port).has_ws
}

pub fn cdp_json_list_body(port: u16) -> Option<String> {
    cdp_http_get_body(port, "/json/list").ok().flatten()
}

/// Один проход: TCP → /json/version → /json/list.
pub fn probe_cdp(port: u16) -> CdpProbe {
    probe_cdp_with_timeout(port, 2000)
}

/// Быстрый probe для скана LISTEN (не CDP-сервисы не должны жечь секунды).
pub fn probe_cdp_quick(port: u16) -> CdpProbe {
    probe_cdp_with_timeout(port, 280)
}

fn probe_cdp_with_timeout(port: u16, http_ms: u64) -> CdpProbe {
    if port == 0 {
        return CdpProbe {
            tcp_ok: false,
            version_ok: false,
            list_ok: false,
            list_empty: false,
            has_ws: false,
            detail: "Порт CDP не задан (0)".into(),
        };
    }

    let tcp = tcp_probe_127(port);
    if let Err(ref e) = tcp {
        return CdpProbe {
            tcp_ok: false,
            version_ok: false,
            list_ok: false,
            list_empty: false,
            has_ws: false,
            detail: format!("Порт {port} закрыт: {e}"),
        };
    }

    let version_body = cdp_http_get_body_timeout(port, "/json/version", http_ms)
        .ok()
        .flatten();
    let version_ok = version_body
        .as_ref()
        .map(|b| {
            b.contains("webSocketDebuggerUrl")
                || b.contains("\"Browser\"")
                || b.contains("\"browser\"")
                || b.trim_start().starts_with('{')
        })
        .unwrap_or(false);

    let list_body = cdp_http_get_body_timeout(port, "/json/list", http_ms)
        .ok()
        .flatten();
    let list_ok = list_body.is_some();
    let list_empty = list_body
        .as_ref()
        .map(|b| {
            let t = b.trim();
            t == "[]" || t == "[ ]"
        })
        .unwrap_or(false);
    let has_ws = list_body
        .as_ref()
        .map(|b| b.contains("webSocketDebuggerUrl"))
        .unwrap_or(false);

    let detail = if has_ws {
        format!("CDP готов: {} (есть webSocketDebuggerUrl)", cdp_json_list_url(port))
    } else if version_ok && list_empty {
        format!("/json/version ответил, но /json/list пуст []")
    } else if version_ok && list_ok {
        format!("/json/version и /json/list ответили, но webSocketDebuggerUrl ещё нет")
    } else if version_ok {
        format!("/json/version ответил, /json/list недоступен")
    } else if list_ok && list_empty {
        format!("/json/list пуст [] (ждём цель)")
    } else if list_ok {
        format!("/json/list ответил без webSocketDebuggerUrl")
    } else {
        format!(
            "Порт {port} открыт, но не ответили ни {} ни {}",
            cdp_json_version_url(port),
            cdp_json_list_url(port)
        )
    };

    CdpProbe {
        tcp_ok: true,
        version_ok,
        list_ok,
        list_empty,
        has_ws,
        detail,
    }
}

fn io_err_label(e: &std::io::Error) -> String {
    match e.kind() {
        std::io::ErrorKind::ConnectionRefused => "Connection Refused".into(),
        std::io::ErrorKind::TimedOut => "Timeout".into(),
        _ => e.to_string(),
    }
}

/// TCP к loopback: сначала 127.0.0.1, затем ::1.
/// Короткий таймаут: на Win закрытый порт часто даёт TimedOut, а не Refused.
fn tcp_connect_loopback(port: u16) -> Result<(TcpStream, &'static str), String> {
    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
    const TO: Duration = Duration::from_millis(120);
    let v4 = SocketAddr::new(IpAddr::V4(Ipv4Addr::new(127, 0, 0, 1)), port);
    match TcpStream::connect_timeout(&v4, TO) {
        Ok(s) => return Ok((s, "127.0.0.1")),
        Err(e4) => {
            let v6 = SocketAddr::new(IpAddr::V6(Ipv6Addr::LOCALHOST), port);
            match TcpStream::connect_timeout(&v6, TO) {
                Ok(s) => Ok((s, "::1")),
                Err(e6) => Err(format!("{} (и ::1: {})", io_err_label(&e4), io_err_label(&e6))),
            }
        }
    }
}

fn tcp_probe_127(port: u16) -> Result<(), String> {
    tcp_connect_loopback(port).map(|_| ())
}

/// GET path на loopback. Host всегда 127.0.0.1; сокет — 127.0.0.1 или ::1.
fn cdp_http_get_body_timeout(
    port: u16,
    path: &str,
    read_ms: u64,
) -> Result<Option<String>, String> {
    use std::io::{Read, Write};

    let path = if path.starts_with('/') {
        path.to_string()
    } else {
        format!("/{path}")
    };
    let (mut stream, peer) = tcp_connect_loopback(port)?;
    let _ = stream.set_read_timeout(Some(Duration::from_millis(read_ms.max(80))));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(300)));
    let req = format!(
        "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\nAccept: application/json,*/*\r\n\r\n"
    );
    stream
        .write_all(req.as_bytes())
        .map_err(|e| format!("write@{peer}: {e}"))?;

    let mut buf = Vec::with_capacity(16_384);
    let mut tmp = [0u8; 8192];
    let deadline = Instant::now() + Duration::from_millis(read_ms.max(80) + 50);
    loop {
        if Instant::now() >= deadline {
            break;
        }
        match stream.read(&mut tmp) {
            Ok(0) => break,
            Ok(n) => {
                buf.extend_from_slice(&tmp[..n]);
                if buf.len() > 1_000_000 || buf.windows(4).any(|w| w == b"\r\n\r\n") {
                    // дочитаем чуть-чуть после заголовков
                    if buf.len() > 512 && text_has_http_body_start(&buf) {
                        // ещё один короткий read
                        match stream.read(&mut tmp) {
                            Ok(n2) if n2 > 0 => buf.extend_from_slice(&tmp[..n2]),
                            _ => {}
                        }
                        break;
                    }
                }
            }
            Err(e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut =>
            {
                break;
            }
            Err(_) => break,
        }
    }
    if buf.is_empty() {
        return Ok(None);
    }
    let text = String::from_utf8_lossy(&buf);
    if text.starts_with("HTTP/1.") {
        let code = text
            .split(|c: char| c == ' ' || c == '\r' || c == '\n')
            .nth(1)
            .and_then(|s| s.parse::<u16>().ok())
            .unwrap_or(0);
        if !(200..300).contains(&code) {
            return Err(format!("HTTP {code} на {path}"));
        }
    }
    let body = text
        .split("\r\n\r\n")
        .nth(1)
        .or_else(|| text.split("\n\n").nth(1))
        .unwrap_or("")
        .trim()
        .to_string();
    if body.is_empty() {
        Ok(None)
    } else {
        Ok(Some(body))
    }
}

fn text_has_http_body_start(buf: &[u8]) -> bool {
    buf.windows(4).any(|w| w == b"\r\n\r\n")
}

fn cdp_http_get_body(port: u16, path: &str) -> Result<Option<String>, String> {
    cdp_http_get_body_timeout(port, path, 2000)
}

/// Порты, которые сейчас имеет смысл трогать: кандидаты ∩ LISTEN + все LISTEN loopback.
fn ports_worth_probing(candidates: &[u16]) -> Vec<u16> {
    let mut out: Vec<u16> = Vec::new();
    let push = |out: &mut Vec<u16>, p: u16| {
        if p > 0 && !out.contains(&p) {
            out.push(p);
        }
    };
    for &p in candidates {
        push(&mut out, p);
    }
    // сессионный порт — всегда в списке опроса
    if let Some(p) = crate::session_cleanup::current_cdp_port() {
        push(&mut out, p);
    }
    out
}

/// Найти живой CDP среди кандидатов / _currentCdpPort.
pub fn find_responding_cdp_port(candidates: &[u16]) -> Option<(u16, CdpProbe)> {
    let mut tried = std::collections::HashSet::new();
    let cand_set: std::collections::HashSet<u16> = candidates.iter().copied().collect();
    for port in ports_worth_probing(candidates) {
        if !tried.insert(port) {
            continue;
        }
        // кандидаты — полный timeout; чужие LISTEN — quick, иначе скан тормозит
        let p = if cand_set.contains(&port) {
            probe_cdp(port)
        } else {
            probe_cdp_quick(port)
        };
        if p.has_ws || p.version_ok || p.list_ok {
            eprintln!("[YOFU CDP] found live :{port} · {}", p.detail);
            return Some((port, p));
        }
    }
    None
}

/// Ждём CDP (12 с / 300 мс): каждый тик перечитываем LISTEN и ищем /json/*.
pub fn wait_cdp_ready_ports(
    ports: &[u16],
    wait: Duration,
    poll_ms: u64,
) -> (CdpWaitOutcome, u16, CdpProbe) {
    let primary = ports
        .iter()
        .copied()
        .find(|p| *p > 0)
        .or_else(crate::session_cleanup::current_cdp_port)
        .unwrap_or(0);
    if primary == 0 {
        return (
            CdpWaitOutcome::Silent,
            0,
            CdpProbe {
                tcp_ok: false,
                version_ok: false,
                list_ok: false,
                list_empty: false,
                has_ws: false,
                detail: "CDP порт не задан (нет сессии / кандидатов)".into(),
            },
        );
    }
    let mut last = CdpProbe {
        tcp_ok: false,
        version_ok: false,
        list_ok: false,
        list_empty: false,
        has_ws: false,
        detail: format!("ожидание CDP (старт с :{primary})"),
    };
    let mut active = primary;

    if let Some((p, snap)) = find_responding_cdp_port(ports) {
        active = p;
        last = snap;
        if last.has_ws {
            return (CdpWaitOutcome::Ready, active, last);
        }
    }

    let deadline = Instant::now() + wait;
    let mut saw_http = last.version_ok || last.list_ok;
    while Instant::now() < deadline {
        thread::sleep(Duration::from_millis(poll_ms.max(50)));
        if let Some((p, snap)) = find_responding_cdp_port(ports) {
            active = p;
            last = snap;
            if last.has_ws {
                return (CdpWaitOutcome::Ready, active, last);
            }
            if last.version_ok || last.list_ok {
                saw_http = true;
            }
        }
    }

    if let Some((p, snap)) = find_responding_cdp_port(ports) {
        active = p;
        last = snap;
    }

    let listen_now = crate::process::localhost_listening_ports_from(1024);
    let outcome = if last.has_ws {
        CdpWaitOutcome::Ready
    } else if saw_http || last.version_ok || last.list_ok {
        if last.list_empty {
            last.detail = format!(
                "/json/version ответил на :{active}, но /json/list пуст []"
            );
        }
        CdpWaitOutcome::HttpOnly
    } else {
        last.detail = format!(
            "За {} с CDP молчал. кандидаты=[{}] listen=[{}] last=:{} {}",
            wait.as_secs(),
            ports
                .iter()
                .map(|p| p.to_string())
                .collect::<Vec<_>>()
                .join(","),
            listen_now
                .iter()
                .take(24)
                .map(|p| p.to_string())
                .collect::<Vec<_>>()
                .join(","),
            active,
            last.detail
        );
        CdpWaitOutcome::Silent
    };
    (outcome, active, last)
}

/// Совместимость: один порт.
pub fn wait_cdp_ready(port: u16, wait: Duration, poll_ms: u64) -> (CdpWaitOutcome, CdpProbe) {
    let (o, _p, probe) = wait_cdp_ready_ports(&[port], wait, poll_ms);
    (o, probe)
}

fn terminate_pid(pid: u32) -> Result<(), String> {
    if pid == 0 || pid == std::process::id() {
        return Ok(());
    }
    let result = std::panic::catch_unwind(|| {
        #[cfg(windows)]
        {
            use windows::Win32::Foundation::CloseHandle;
            use windows::Win32::System::Threading::{OpenProcess, TerminateProcess, PROCESS_TERMINATE};
            unsafe {
                let h = match OpenProcess(PROCESS_TERMINATE, false, pid) {
                    Ok(h) => h,
                    Err(_) => return,
                };
                let _ = TerminateProcess(h, 1);
                let _ = CloseHandle(h);
            }
        }
        #[cfg(not(windows))]
        {
            let _ = pid;
        }
    });
    let _ = result;
    Ok(())
}

fn store_path() -> Result<PathBuf, String> {
    let base = dirs::data_dir().ok_or("Нет папки данных пользователя")?;
    let dir = base.join("YOFU");
    fs::create_dir_all(&dir).map_err(|e| format!("YOFU data: {e}"))?;
    Ok(dir.join(STORE_NAME))
}

fn watched() -> &'static Mutex<Vec<WatchedApp>> {
    static W: OnceLock<Mutex<Vec<WatchedApp>>> = OnceLock::new();
    W.get_or_init(|| Mutex::new(load_watched().unwrap_or_default()))
}

fn suppress() -> &'static Mutex<HashMap<String, Instant>> {
    static S: OnceLock<Mutex<HashMap<String, Instant>>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(HashMap::new()))
}

fn load_watched() -> Result<Vec<WatchedApp>, String> {
    let path = store_path()?;
    if !path.exists() {
        return Ok(vec![]);
    }
    let raw = fs::read_to_string(&path).map_err(|e| e.to_string())?;
    serde_json::from_str(&raw).map_err(|e| e.to_string())
}

fn save_watched(list: &[WatchedApp]) -> Result<(), String> {
    let path = store_path()?;
    let raw = serde_json::to_string_pretty(list).map_err(|e| e.to_string())?;
    fs::write(path, raw).map_err(|e| e.to_string())
}

fn norm_path(s: &str) -> String {
    s.replace('/', "\\").trim_end_matches('\\').to_ascii_lowercase()
}

/// Есть ли CDP-флаги в package.json папки (корень или www/).
pub fn folder_has_cdp_flags(root: &Path) -> bool {
    package_already_has_cdp(root)
        || package_json_has_cdp(&root.join("www").join("package.json"))
}

/// Записать --remote-debugging-port=9222 в package.json навсегда.
/// Ok(true)=записали сейчас; Ok(false)=уже было.
pub fn ensure_chromium_args(root: &Path) -> Result<bool, String> {
    let relauncher = CdpRelauncher {
        exe: root.join("_"),
        workdir: root.to_path_buf(),
    };
    relauncher.ensure_cdp_in_package()
}

/// Есть ли в chromium-args --remote-debugging-port=… (единоразовоая инициализация уже сделана).
pub fn folder_has_remote_debugging(root: &Path) -> bool {
    folder_has_cdp_flags(root)
}

pub fn register_watched_app(exe: &Path, workdir: &Path, name: Option<&str>) -> Result<(), String> {
    let work = if workdir.as_os_str().is_empty() {
        exe.parent().unwrap_or(workdir).to_path_buf()
    } else {
        workdir.to_path_buf()
    };
    let entry = WatchedApp {
        exe: exe.display().to_string(),
        workdir: work.display().to_string(),
        name: name
            .map(|s| s.to_string())
            .unwrap_or_else(|| {
                exe.file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("app")
                    .to_string()
            }),
    };
    let key = norm_path(&entry.exe);
    let mut list = watched().lock();
    if let Some(existing) = list.iter_mut().find(|a| norm_path(&a.exe) == key) {
        existing.workdir = entry.workdir;
        if !entry.name.is_empty() {
            existing.name = entry.name;
        }
    } else {
        list.push(entry);
        if list.len() > 64 {
            let drain = list.len() - 64;
            list.drain(0..drain);
        }
    }
    save_watched(&list)
}

fn mark_suppress(exe_key: &str) {
    suppress().lock().insert(exe_key.to_string(), Instant::now());
}

fn is_suppressed(exe_key: &str) -> bool {
    let mut map = suppress().lock();
    map.retain(|_, t| t.elapsed() < Duration::from_secs(6));
    map.contains_key(exe_key)
}

fn cmdline_has_cdp(cmdline: &str) -> bool {
    crate::process::parse_remote_debugging_port(cmdline).is_some()
}

fn find_package_json_path(workdir: &Path) -> Option<PathBuf> {
    let root = workdir.join("package.json");
    if root.is_file() {
        return Some(root);
    }
    let www = workdir.join("www").join("package.json");
    if www.is_file() {
        return Some(www);
    }
    None
}

fn package_json_has_cdp(pkg: &Path) -> bool {
    let Ok(raw) = fs::read_to_string(pkg) else {
        return false;
    };
    let Ok(v) = serde_json::from_str::<Value>(&raw) else {
        return false;
    };
    let args = v.get("chromium-args").and_then(|x| x.as_str()).unwrap_or("");
    args.split_whitespace()
        .any(|a| a.starts_with("--remote-debugging-port="))
        && args
            .split_whitespace()
            .any(|a| a.starts_with("--remote-allow-origins="))
}

fn package_already_has_cdp(workdir: &Path) -> bool {
    package_json_has_cdp(&workdir.join("package.json"))
}

fn find_watched_for_exe(exe_path: &str) -> Option<WatchedApp> {
    let key = norm_path(exe_path);
    if key.is_empty() {
        return None;
    }
    watched()
        .lock()
        .iter()
        .find(|a| norm_path(&a.exe) == key)
        .cloned()
}

fn handle_started_pid(pid: u32) {
    if pid == 0 || pid == std::process::id() {
        return;
    }
    thread::sleep(Duration::from_millis(80));
    let Ok(exe_path) = crate::process::exe_path_for_pid(pid) else {
        return;
    };
    let Some(app) = find_watched_for_exe(&exe_path) else {
        return;
    };
    let key = norm_path(&app.exe);
    if is_suppressed(&key) {
        return;
    }
    let cmdline = crate::process::command_line_for_pid(pid).unwrap_or_default();
    if cmdline_has_cdp(&cmdline) || package_already_has_cdp(Path::new(&app.workdir)) {
        return;
    }
    mark_suppress(&key);
    if let Ok(r) = CdpRelauncher::new(PathBuf::from(&app.exe)) {
        let _ = r.run();
    }
}

pub fn start_process_watcher() {
    static STARTED: AtomicBool = AtomicBool::new(false);
    if STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    thread::Builder::new()
        .name("yofu-cdp-wmi".into())
        .spawn(|| {
            #[cfg(windows)]
            if let Err(e) = wmi_process_start_loop() {
                eprintln!("[YOFU] CDP WMI watcher: {e}");
            }
        })
        .ok();
}

#[cfg(windows)]
fn wmi_process_start_loop() -> Result<(), String> {
    use windows::core::{BSTR, VARIANT};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoInitializeSecurity, CoSetProxyBlanket,
        CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, EOAC_NONE, RPC_C_AUTHN_LEVEL_DEFAULT,
        RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE,
    };
    use windows::Win32::System::Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE};
    use windows::Win32::System::Wmi::{
        IEnumWbemClassObject, IWbemClassObject, IWbemLocator, IWbemServices, WBEM_FLAG_FORWARD_ONLY,
        WBEM_FLAG_RETURN_IMMEDIATELY, WBEM_GENERIC_FLAG_TYPE, WBEM_INFINITE, WbemLocator,
    };

    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED)
            .ok()
            .map_err(|e| format!("CoInitializeEx: {e}"))?;
        let _ = CoInitializeSecurity(
            None,
            -1,
            None,
            None,
            RPC_C_AUTHN_LEVEL_DEFAULT,
            RPC_C_IMP_LEVEL_IMPERSONATE,
            None,
            EOAC_NONE,
            None,
        );

        let locator: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)
            .map_err(|e| format!("WbemLocator: {e}"))?;
        let svc: IWbemServices = locator
            .ConnectServer(
                &BSTR::from("ROOT\\CIMV2"),
                &BSTR::new(),
                &BSTR::new(),
                &BSTR::new(),
                0,
                &BSTR::new(),
                None,
            )
            .map_err(|e| format!("ConnectServer: {e}"))?;

        CoSetProxyBlanket(
            &svc,
            RPC_C_AUTHN_WINNT,
            RPC_C_AUTHZ_NONE,
            None,
            RPC_C_AUTHN_LEVEL_CALL,
            RPC_C_IMP_LEVEL_IMPERSONATE,
            None,
            EOAC_NONE,
        )
        .map_err(|e| format!("CoSetProxyBlanket: {e}"))?;

        let enumerator: IEnumWbemClassObject = svc
            .ExecNotificationQuery(
                &BSTR::from("WQL"),
                &BSTR::from("SELECT ProcessID FROM Win32_ProcessStartTrace"),
                WBEM_GENERIC_FLAG_TYPE(WBEM_FLAG_FORWARD_ONLY.0 | WBEM_FLAG_RETURN_IMMEDIATELY.0),
                None,
            )
            .map_err(|e| format!("Win32_ProcessStartTrace: {e}"))?;

        loop {
            let mut row: [Option<IWbemClassObject>; 1] = [None];
            let mut returned = 0u32;
            let hr = enumerator.Next(WBEM_INFINITE, &mut row, &mut returned);
            if hr.is_err() || returned == 0 {
                thread::sleep(Duration::from_millis(50));
                continue;
            }
            let Some(obj) = row[0].take() else {
                continue;
            };
            let mut val = VARIANT::default();
            if obj.Get(&BSTR::from("ProcessID"), 0, &mut val, None, None).is_err() {
                continue;
            }
            let pid = u32::try_from(&val).unwrap_or(0);
            if pid != 0 {
                handle_started_pid(pid);
            }
        }
    }
}

pub fn on_web_app_seen(exe: Option<&Path>, root: Option<&Path>, name: Option<&str>) {
    let workdir = root
        .map(PathBuf::from)
        .or_else(|| exe.and_then(|e| e.parent().map(|p| p.to_path_buf())));
    let exe_path = exe
        .map(PathBuf::from)
        .or_else(|| workdir.as_ref().and_then(|w| pick_exe_near(w)));

    if let (Some(exe), Some(dir)) = (exe_path, workdir) {
        let _ = register_watched_app(&exe, &dir, name);
    }
}

fn pick_exe_near(root: &Path) -> Option<PathBuf> {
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
    exes.sort_by_key(|p| {
        let n = p
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let bad = n.contains("uninstall") || n.contains("crash") || n.contains("update");
        (bad, n)
    });
    exes.into_iter().next()
}

#[tauri::command]
pub fn cdp_list_watched() -> Result<Vec<WatchedApp>, String> {
    Ok(watched().lock().clone())
}

#[tauri::command]
pub fn cdp_register_app(exe: String, workdir: Option<String>, name: Option<String>) -> Result<(), String> {
    let exe_path = PathBuf::from(&exe);
    let dir = workdir
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| exe_path.parent().map(|p| p.to_path_buf()))
        .ok_or_else(|| "Нет WorkingDirectory".to_string())?;
    register_watched_app(&exe_path, &dir, name.as_deref())
}

/// Ручной перезапуск через тот же пайплайн.
pub fn relaunch_exe(exe: &Path) -> CdpRelaunchResult {
    match CdpRelauncher::new(exe.to_path_buf()) {
        Ok(r) => {
            mark_suppress(&norm_path(&exe.display().to_string()));
            let _ = register_watched_app(exe, &r.workdir, None);
            r.run()
        }
        Err(e) => CdpRelaunchResult {
            ok: false,
            port: 0,
            message: e,
        },
    }
}
