use super::scan::{
    decode_value, encode_value, fmt_addr, parse_addr, scan_compare, type_size, values_equal, Hit,
    MAX_HITS, MAX_HITS_UNKNOWN, SCAN_CHUNK, UI_HIT_LIMIT, YIELD_EVERY_BYTES,
};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

/// Плановый перезапуск игры (ConnectAsync) — не считать Exited «закрытием пользователем».
static IS_RESTARTING: AtomicBool = AtomicBool::new(false);

pub fn begin_planned_restart() {
    IS_RESTARTING.store(true, Ordering::SeqCst);
}

pub fn end_planned_restart() {
    IS_RESTARTING.store(false, Ordering::SeqCst);
}

pub fn is_planned_restart() -> bool {
    IS_RESTARTING.load(Ordering::SeqCst)
}

#[cfg(windows)]
use super::win::ProcessHandle;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ValueType {
    Byte,
    Int16,
    Int,
    Int64,
    Float,
    Double,
}

impl ValueType {
    pub fn as_str(self) -> &'static str {
        match self {
            ValueType::Byte => "byte",
            ValueType::Int16 => "int16",
            ValueType::Int => "int",
            ValueType::Int64 => "int64",
            ValueType::Float => "float",
            ValueType::Double => "double",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ValueTypeArg(pub String);

impl ValueTypeArg {
    pub fn parse(&self) -> Result<ValueType, String> {
        match self.0.as_str() {
            "byte" | "int8" => Ok(ValueType::Byte),
            "int16" | "short" | "2bytes" => Ok(ValueType::Int16),
            "int" | "int32" | "4bytes" => Ok(ValueType::Int),
            "int64" | "8bytes" | "long" => Ok(ValueType::Int64),
            "float" => Ok(ValueType::Float),
            "double" => Ok(ValueType::Double),
            other => Err(format!("Неизвестный тип: {other}")),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionInfo {
    pub kind: String,
    pub name: String,
    pub pid: Option<u32>,
    pub path: Option<String>,
    pub mem_label: String,
    pub attached: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanHitDto {
    pub addr: String,
    pub prev: f64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanResult {
    pub count: usize,
    pub hits: Vec<ScanHitDto>,
    pub truncated: bool,
    pub bytes_scanned: u64,
    pub regions: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveValue {
    pub addr: String,
    pub value: f64,
    pub ok: bool,
    pub frozen: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FreezeInfo {
    pub addr: String,
    pub value: f64,
    #[serde(rename = "type")]
    pub value_type: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatsInfo {
    pub regions: usize,
    pub hit_count: usize,
    pub frozen_count: usize,
    pub bytes_scanned: u64,
    pub kind: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanRequest {
    #[serde(rename = "type")]
    pub value_type: String,
    pub mode: String,
    pub value: Option<f64>,
    pub value2: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryDump {
    pub addr: String,
    pub length: usize,
    pub hex: String,
    pub ascii: String,
}

struct FreezeEntry {
    value: f64,
    value_type: ValueType,
}

enum Backend {
    #[cfg(windows)]
    Process(ProcessHandle),
    File {
        path: PathBuf,
        data: Vec<u8>,
        dirty: bool,
    },
}

struct Session {
    name: String,
    backend: Backend,
    value_type: ValueType,
    hits: Vec<Hit>,
    scanned: bool,
    frozen: HashMap<u64, FreezeEntry>,
    last_bytes: u64,
    last_regions: usize,
}

impl Session {
    fn kind(&self) -> &'static str {
        match self.backend {
            #[cfg(windows)]
            Backend::Process(_) => "process",
            Backend::File { .. } => "file",
        }
    }

    fn info(&self) -> SessionInfo {
        match &self.backend {
            #[cfg(windows)]
            Backend::Process(p) => SessionInfo {
                kind: "process".into(),
                name: self.name.clone(),
                pid: Some(p.pid),
                path: crate::process::exe_path_for_pid(p.pid).ok(),
                mem_label: format!("PID {}", p.pid),
                attached: true,
            },
            Backend::File { path, data, .. } => SessionInfo {
                kind: "file".into(),
                name: self.name.clone(),
                pid: None,
                path: Some(path.to_string_lossy().to_string()),
                mem_label: format!("{:.1} MB", data.len() as f64 / 1048576.0),
                attached: true,
            },
        }
    }

    fn read_at(&self, addr: u64, buf: &mut [u8]) -> Result<usize, String> {
        match &self.backend {
            #[cfg(windows)]
            Backend::Process(p) => p.read(addr, buf),
            Backend::File { data, .. } => {
                let start = addr as usize;
                let end = start.saturating_add(buf.len());
                if end > data.len() {
                    return Err("Адрес за пределами файла".into());
                }
                buf.copy_from_slice(&data[start..end]);
                Ok(buf.len())
            }
        }
    }

    fn write_at(&mut self, addr: u64, buf: &[u8]) -> Result<(), String> {
        match &mut self.backend {
            #[cfg(windows)]
            Backend::Process(p) => p.write(addr, buf),
            Backend::File { data, dirty, .. } => {
                let start = addr as usize;
                let end = start.saturating_add(buf.len());
                if end > data.len() {
                    return Err("Адрес за пределами файла".into());
                }
                data[start..end].copy_from_slice(buf);
                *dirty = true;
                Ok(())
            }
        }
    }

    fn read_value(&self, addr: u64, ty: ValueType) -> Result<f64, String> {
        let need = type_size(ty);
        let mut buf = vec![0u8; need];
        let n = self.read_at(addr, &mut buf)?;
        if n < need {
            return Err("Короткое чтение".into());
        }
        decode_value(&buf, ty).ok_or_else(|| "Не удалось разобрать значение".into())
    }

    fn write_value(&mut self, addr: u64, ty: ValueType, value: f64) -> Result<(), String> {
        let bytes = encode_value(value, ty);
        self.write_at(addr, &bytes)
    }

    fn read_dump(&self, addr: u64, length: usize) -> Result<MemoryDump, String> {
        let len = length.clamp(16, 512);
        let mut buf = vec![0u8; len];
        let n = self.read_at(addr, &mut buf)?;
        let view = &buf[..n];
        let hex = view
            .iter()
            .map(|b| format!("{b:02X}"))
            .collect::<Vec<_>>()
            .join(" ");
        let ascii = view
            .iter()
            .map(|b| {
                let c = *b as char;
                if c.is_ascii_graphic() || c == ' ' {
                    c
                } else {
                    '·'
                }
            })
            .collect();
        Ok(MemoryDump {
            addr: fmt_addr(addr),
            length: n,
            hex,
            ascii,
        })
    }

    fn apply_freezes(&mut self) {
        let items: Vec<(u64, ValueType, f64)> = self
            .frozen
            .iter()
            .map(|(a, e)| (*a, e.value_type, e.value))
            .collect();
        for (addr, ty, value) in items {
            let _ = self.write_value(addr, ty, value);
        }
    }

    fn first_scan(&mut self, req: &ScanRequest) -> Result<ScanResult, String> {
        let ty = ValueTypeArg(req.value_type.clone()).parse()?;
        self.value_type = ty;
        self.hits.clear();
        if self.hits.capacity() > MAX_HITS {
            self.hits.shrink_to(MAX_HITS);
        }
        self.scanned = true;

        let mode = req.mode.as_str();
        let hit_cap = if mode == "unknown" {
            MAX_HITS_UNKNOWN
        } else {
            MAX_HITS
        };
        // CE: Writable. Unknown — в основном private.
        let writable_only = true;
        let mut regions_meta: Vec<(u64, usize)> = Vec::new();
        match &self.backend {
            #[cfg(windows)]
            Backend::Process(p) => {
                for r in p.regions(writable_only)? {
                    if mode == "unknown" && !r.private {
                        continue;
                    }
                    regions_meta.push((r.base, r.size));
                }
            }
            Backend::File { data, .. } => {
                regions_meta.push((0, data.len()));
            }
        }

        if regions_meta.is_empty() {
            return Err("Нет writable-регионов. Запустите YOFU от администратора.".into());
        }

        let mut bytes = 0u64;
        let mut since_yield = 0u64;
        let mut ok_capacity = true;
        let mut chunk = vec![0u8; SCAN_CHUNK];
        let step = type_size(ty);
        let yield_every = if mode == "unknown" {
            YIELD_EVERY_BYTES / 2
        } else {
            YIELD_EVERY_BYTES
        };
        let yield_ms = if mode == "unknown" { 4 } else { 1 };

        for (base, size) in regions_meta.iter().copied() {
            let mut offset = 0usize;
            while offset < size {
                let want = (size - offset).min(chunk.len());
                let slice = &mut chunk[..want];
                let addr = base + offset as u64;
                let read_n = match self.read_at(addr, slice) {
                    Ok(n) => n,
                    Err(_) => {
                        offset += want;
                        continue;
                    }
                };
                if read_n >= step {
                    bytes += read_n as u64;
                    since_yield += read_n as u64;
                    ok_capacity = scan_compare(
                        addr,
                        &slice[..read_n],
                        ty,
                        mode,
                        req.value,
                        req.value2,
                        &mut self.hits,
                        hit_cap,
                    )?;
                }
                if since_yield >= yield_every {
                    since_yield = 0;
                    thread::sleep(Duration::from_millis(yield_ms));
                }
                if !ok_capacity {
                    break;
                }
                offset += want;
            }
            if !ok_capacity {
                break;
            }
        }

        self.last_bytes = bytes;
        self.last_regions = regions_meta.len();

        if self.hits.is_empty() && bytes == 0 {
            return Err("Не удалось прочитать память процесса. Нужны права администратора.".into());
        }
        let mut dto = self.scan_dto();
        if !ok_capacity {
            dto.truncated = true;
            dto.note = Some(format!(
                "Слишком много совпадений (>{hit_cap}). Список обрезан — реальное значение могло не попасть. Возьмите более редкое число или сузьте типом."
            ));
        }
        Ok(dto)
    }

    fn next_scan(&mut self, req: &ScanRequest) -> Result<ScanResult, String> {
        if !self.scanned {
            return Err("Сначала выполните первый скан".into());
        }
        if self.hits.is_empty() {
            return Err("Список адресов пуст. Сделайте новый первый скан.".into());
        }
        let ty = self.value_type;
        let mode = req.mode.as_str();
        let before = self.hits.len();
        let mut next = Vec::with_capacity(self.hits.len().min(65_536));
        let need = type_size(ty);
        let mut buf = vec![0u8; need];
        let mut read_fail = 0usize;

        let mut checked = 0usize;
        for h in &self.hits {
            match self.read_at(h.addr, &mut buf) {
                Ok(n) if n >= need => {}
                _ => {
                    read_fail += 1;
                    continue;
                }
            }
            let Some(cur) = decode_value(&buf, ty) else {
                continue;
            };
            let ok = match mode {
                "exact" => {
                    let v = req.value.ok_or("Нужно значение")?;
                    values_equal(cur, v, ty)
                }
                "bigger" => {
                    let v = req.value.ok_or("Нужно значение")?;
                    cur > v
                }
                "smaller" => {
                    let v = req.value.ok_or("Нужно значение")?;
                    cur < v
                }
                "between" => {
                    let a = req.value.ok_or("Нужно значение от")?;
                    let b = req.value2.ok_or("Нужно значение до")?;
                    let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
                    cur >= lo && cur <= hi
                }
                "increased" => cur > h.prev,
                "decreased" => cur < h.prev,
                "changed" => !values_equal(cur, h.prev, ty),
                "unchanged" => values_equal(cur, h.prev, ty),
                "unknown" => true,
                other => return Err(format!("Неизвестный режим: {other}")),
            };
            if ok {
                next.push(Hit {
                    addr: h.addr,
                    prev: cur,
                });
            }
            checked += 1;
            if checked % 4096 == 0 {
                thread::sleep(Duration::from_millis(1));
            }
        }

        // Как CE: в таблице остаются ТОЛЬКО совпавшие; остальные убираем из обзора
        let found = next.len();
        self.hits = next;
        let mut dto = self.scan_dto();
        if found == 0 {
            dto.note = Some(if read_fail > before / 2 {
                "Не удалось прочитать адреса. Игра закрыта или нужны права администратора.".into()
            } else {
                format!(
                    "0 из {before}. Как в CE: несовпавшие убраны. Проверьте НОВОЕ число или сделайте новый первый скан."
                )
            });
        } else {
            dto.note = Some(format!("Как в CE: {before} → {found} (остались только совпавшие)"));
        }
        Ok(dto)
    }

    fn scan_dto(&self) -> ScanResult {
        let hits: Vec<ScanHitDto> = self
            .hits
            .iter()
            .take(UI_HIT_LIMIT)
            .map(|h| ScanHitDto {
                addr: fmt_addr(h.addr),
                prev: h.prev,
            })
            .collect();
        ScanResult {
            count: self.hits.len(),
            truncated: self.hits.len() > UI_HIT_LIMIT,
            hits,
            bytes_scanned: self.last_bytes,
            regions: self.last_regions,
            note: None,
        }
    }

    fn save_file(&mut self) -> Result<(), String> {
        match &mut self.backend {
            Backend::File { path, data, dirty } => {
                use std::io::Write;
                let mut f = fs::OpenOptions::new()
                    .write(true)
                    .truncate(true)
                    .create(true)
                    .open(path)
                    .map_err(|e| format!("Открытие файла: {e}"))?;
                f.write_all(data.as_slice())
                    .map_err(|e| format!("Запись файла: {e}"))?;
                f.sync_all().map_err(|e| format!("Сброс на диск: {e}"))?;
                *dirty = false;
                Ok(())
            }
            #[cfg(windows)]
            Backend::Process(_) => Err("Сохранение доступно только в режиме файла".into()),
        }
    }
}

pub struct AppMemory {
    inner: Arc<Mutex<Option<Session>>>,
}

impl AppMemory {
    pub fn new() -> Self {
        #[cfg(windows)]
        super::win::enable_debug_privilege();

        let inner: Arc<Mutex<Option<Session>>> = Arc::new(Mutex::new(None));
        let freeze_state = Arc::clone(&inner);
        // Как CE: пока значение «заморожено» — периодически переписываем в RAM
        thread::spawn(move || loop {
            if crate::session_cleanup::polls_cancelled() {
                thread::sleep(Duration::from_millis(200));
                continue;
            }
            let has_freeze = {
                let guard = freeze_state.lock();
                guard
                    .as_ref()
                    .map(|s| !s.frozen.is_empty())
                    .unwrap_or(false)
            };
            thread::sleep(Duration::from_millis(if has_freeze { 50 } else { 800 }));
            if crate::session_cleanup::polls_cancelled() {
                continue;
            }
            let mut guard = freeze_state.lock();
            if let Some(session) = guard.as_mut() {
                if !session.frozen.is_empty() {
                    session.apply_freezes();
                }
            }
        });
        Self { inner }
    }
}

fn state<'a>(app: &'a tauri::State<'_, AppMemory>) -> &'a Mutex<Option<Session>> {
    &app.inner
}

impl AppMemory {
    /// Другой pid или уже мёртвый процесс — сессию в None, следующая создаётся заново.
    pub fn reset_stale_pid(&self, new_pid: u32) -> bool {
        let stale = {
            let guard = self.inner.lock();
            match guard.as_ref() {
                #[cfg(windows)]
                Some(session) => match &session.backend {
                    Backend::Process(p) => {
                        p.pid != new_pid || !crate::process::process_alive(p.pid)
                    }
                    Backend::File { .. } => false,
                },
                #[cfg(not(windows))]
                Some(_) => false,
                None => false,
            }
        };
        if !stale {
            return false;
        }
        *self.inner.lock() = None;
        let _ = crate::unity_mono_mem::unity_mono_detach();
        crate::nw_inject::reset_connection_state();
        crate::session_cleanup::set_current_target(None, None, None);
        true
    }
}

#[tauri::command]
pub fn attach_process(
    app: tauri::State<'_, AppMemory>,
    pid: u32,
    name: String,
) -> Result<SessionInfo, String> {
    #[cfg(not(windows))]
    {
        let _ = (pid, name);
        return Err("Память процессов поддерживается только на Windows".into());
    }
    #[cfg(windows)]
    {
        let wiped = app.reset_stale_pid(pid);
        let handle = ProcessHandle::open(pid)?;
        let mut session = Session {
            name: name.clone(),
            backend: Backend::Process(handle),
            value_type: ValueType::Int,
            hits: Vec::new(),
            scanned: false,
            frozen: HashMap::new(),
            last_bytes: 0,
            last_regions: 0,
        };
        // Ранее сохранённые правки — один раз пишем в RAM, БЕЗ freeze
        // (часто меняющиеся адреса фризить опасно — вылет игры)
        if let Ok(entries) = crate::patches::load_patch(name) {
            for e in entries {
                if let (Ok(address), Ok(ty)) = (
                    parse_addr(&e.addr),
                    ValueTypeArg(e.value_type.clone()).parse(),
                ) {
                    let _ = session.write_value(address, ty, e.value);
                }
            }
        }
        let info = session.info();
        *state(&app).lock() = Some(session);
        if wiped {
            let exe = crate::process::exe_path_for_pid(pid).ok();
            crate::session_cleanup::set_current_target(Some(pid), exe.as_deref(), None);
        }
        Ok(info)
    }
}

#[tauri::command]
pub fn attach_file(
    app: tauri::State<'_, AppMemory>,
    path: String,
    name: String,
) -> Result<SessionInfo, String> {
    let p = PathBuf::from(&path);
    let meta = fs::metadata(&p).map_err(|e| format!("Файл: {e}"))?;
    // CE открывает большие сейвы — мягкий потолок, не «ошибка объёма» на 512MB
    if meta.len() > 2 * 1024 * 1024 * 1024 {
        return Err("Файл больше 2 ГБ. Разбейте сейв или откройте меньший файл.".into());
    }
    let data = fs::read(&p).map_err(|e| format!("Чтение файла: {e}"))?;
    let mut session = Session {
        name: name.clone(),
        backend: Backend::File {
            path: p,
            data,
            dirty: false,
        },
        value_type: ValueType::Int,
        hits: Vec::new(),
        scanned: false,
        frozen: HashMap::new(),
        last_bytes: 0,
        last_regions: 0,
    };
    // ранее сохранённые правки — снова вшить в файл на диске
    if let Ok(entries) = crate::patches::load_patch(name) {
        let mut changed = false;
        for e in entries {
            if let (Ok(address), Ok(ty)) = (
                parse_addr(&e.addr),
                ValueTypeArg(e.value_type.clone()).parse(),
            ) {
                if session.write_value(address, ty, e.value).is_ok() {
                    changed = true;
                }
            }
        }
        if changed {
            let _ = session.save_file();
        }
    }
    let info = session.info();
    *state(&app).lock() = Some(session);
    Ok(info)
}

/// Мягкий detach памяти (без отката bak/temp) — например при закрытии игры.
#[tauri::command]
pub fn detach(app: tauri::State<'_, AppMemory>) -> Result<(), String> {
    *state(&app).lock() = None;
    Ok(())
}

/// «Отключиться»: ResetToInitialState. По умолчанию хуки на диске сохраняем.
#[tauri::command]
pub fn disconnect_and_cleanup(
    app: tauri::State<'_, AppMemory>,
    preserve_hook: Option<bool>,
) -> Result<(), String> {
    let handle = crate::orb_native::try_app_handle();
    let _ = crate::session_cleanup::cleanup_session(
        handle.as_ref(),
        crate::session_cleanup::CleanupOpts {
            preserve_hook: preserve_hook.unwrap_or(true),
        },
    );
    *state(&app).lock() = None;
    Ok(())
}

impl AppMemory {
    /// Сбросить hits/freeze/скан (утечка UI между играми), не обязательно detach файла.
    pub fn clear_live_state(&self) {
        let mut guard = self.inner.lock();
        if let Some(session) = guard.as_mut() {
            session.hits.clear();
            session.scanned = false;
            session.frozen.clear();
            session.last_bytes = 0;
            session.last_regions = 0;
        }
        // процессная сессия — полностью снять (PID устарел)
        let drop_process = match guard.as_ref() {
            #[cfg(windows)]
            Some(s) => matches!(s.backend, Backend::Process(_)),
            _ => false,
        };
        if drop_process {
            *guard = None;
        }
    }

    /// Снять сессию, если это процесс с данным PID (игра вылетела).
    pub fn detach_if_pid(&self, pid: u32) -> bool {
        if is_planned_restart() {
            return false;
        }
        let mut guard = self.inner.lock();
        let dead = match guard.as_ref() {
            #[cfg(windows)]
            Some(s) => match &s.backend {
                Backend::Process(p) => p.pid == pid,
                _ => false,
            },
            #[cfg(not(windows))]
            Some(_) => false,
            None => false,
        };
        if dead {
            *guard = None;
        }
        dead
    }

    /// После планового рестарта — открыть новый PID, не сбрасывая имя сессии.
    pub fn rebind_to_pid(&self, new_pid: u32) -> Result<Option<SessionInfo>, String> {
        #[cfg(not(windows))]
        {
            let _ = new_pid;
            return Ok(None);
        }
        #[cfg(windows)]
        {
            let mut guard = self.inner.lock();
            let Some(session) = guard.as_mut() else {
                return Ok(None);
            };
            match &session.backend {
                Backend::Process(_) => {
                    let handle = ProcessHandle::open(new_pid)?;
                    session.backend = Backend::Process(handle);
                    // Адреса старого процесса больше невалидны
                    session.hits.clear();
                    session.scanned = false;
                    session.frozen.clear();
                    session.last_bytes = 0;
                    session.last_regions = 0;
                    Ok(Some(session.info()))
                }
                Backend::File { .. } => Ok(None),
            }
        }
    }
}

#[tauri::command]
pub fn get_session_info(app: tauri::State<'_, AppMemory>) -> Result<Option<SessionInfo>, String> {
    Ok(state(&app).lock().as_ref().map(|s| s.info()))
}

#[tauri::command]
pub async fn first_scan(
    app: tauri::State<'_, AppMemory>,
    request: ScanRequest,
) -> Result<ScanResult, String> {
    let inner = Arc::clone(&app.inner);
    tauri::async_runtime::spawn_blocking(move || {
        let mut guard = inner.lock();
        let session = guard.as_mut().ok_or("Нет активной сессии")?;
        session.first_scan(&request)
    })
    .await
    .map_err(|e| format!("Скан прерван: {e}"))?
}

#[tauri::command]
pub async fn next_scan(
    app: tauri::State<'_, AppMemory>,
    request: ScanRequest,
) -> Result<ScanResult, String> {
    let inner = Arc::clone(&app.inner);
    tauri::async_runtime::spawn_blocking(move || {
        let mut guard = inner.lock();
        let session = guard.as_mut().ok_or("Нет активной сессии")?;
        session.next_scan(&request)
    })
    .await
    .map_err(|e| format!("Скан прерван: {e}"))?
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadItem {
    pub addr: String,
    #[serde(rename = "type")]
    pub value_type: String,
}

#[tauri::command]
pub fn read_values(
    app: tauri::State<'_, AppMemory>,
    items: Vec<ReadItem>,
) -> Result<Vec<LiveValue>, String> {
    let guard = state(&app).lock();
    let session = guard.as_ref().ok_or("Нет активной сессии")?;
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let ty = match ValueTypeArg(item.value_type).parse() {
            Ok(t) => t,
            Err(_) => {
                out.push(LiveValue {
                    addr: item.addr,
                    value: 0.0,
                    ok: false,
                    frozen: false,
                });
                continue;
            }
        };
        let addr = match parse_addr(&item.addr) {
            Ok(v) => v,
            Err(_) => {
                out.push(LiveValue {
                    addr: item.addr,
                    value: 0.0,
                    ok: false,
                    frozen: false,
                });
                continue;
            }
        };
        let frozen = session.frozen.contains_key(&addr);
        match session.read_value(addr, ty) {
            Ok(value) => out.push(LiveValue {
                addr: item.addr,
                value,
                ok: true,
                frozen,
            }),
            Err(_) => out.push(LiveValue {
                addr: item.addr,
                value: 0.0,
                ok: false,
                frozen,
            }),
        }
    }
    Ok(out)
}

#[tauri::command]
pub fn write_value(
    app: tauri::State<'_, AppMemory>,
    addr: String,
    value: f64,
    value_type: String,
) -> Result<(), String> {
    let ty = ValueTypeArg(value_type.clone()).parse()?;
    let address = parse_addr(&addr)?;
    let mut guard = state(&app).lock();
    let session = guard.as_mut().ok_or("Нет активной сессии")?;
    session.write_value(address, ty, value)?;

    // проверка: значение реально легло в этот адрес
    match session.read_value(address, ty) {
        Ok(got) if values_equal(got, value, ty) => {}
        Ok(got) => {
            return Err(format!(
                "В RAM по адресу сейчас {got}, а не {value}. Это не тот адрес (или игра сразу перезаписала)."
            ));
        }
        Err(e) => return Err(format!("Записали, но прочитать обратно не вышло: {e}")),
    }

    // обновить prev в таблице скана — иначе Next «Изменилось» врёт
    for h in &mut session.hits {
        if h.addr == address {
            h.prev = value;
        }
    }

    if let Some(f) = session.frozen.get_mut(&address) {
        f.value = value;
        f.value_type = ty;
    }

    let patch_key = session.name.clone();
    let file_path = match &session.backend {
        Backend::File { path, .. } => Some(path.display().to_string()),
        #[cfg(windows)]
        Backend::Process(_) => None,
    };
    #[cfg(windows)]
    let soft_hold_pid = match &session.backend {
        Backend::Process(p) => Some(p.pid),
        Backend::File { .. } => None,
    };
    #[cfg(not(windows))]
    let soft_hold_pid: Option<u32> = None;

    if matches!(session.backend, Backend::File { .. }) {
        session.save_file()?;
    }
    drop(guard);

    // Короткое удержание (~0.5с), НЕ freeze: игра часто затирает значение на следующем кадре
    if let Some(pid) = soft_hold_pid {
        let bytes = encode_value(value, ty);
        thread::spawn(move || {
            #[cfg(windows)]
            {
                if let Ok(p) = super::win::ProcessHandle::open(pid) {
                    for _ in 0..30 {
                        let _ = p.write(address, &bytes);
                        thread::sleep(Duration::from_millis(16));
                    }
                }
            }
            #[cfg(not(windows))]
            {
                let _ = (pid, bytes, address);
            }
        });
    }

    let type_label = ty.as_str();
    let entry = crate::patches::PatchEntry {
        id: format!("{addr}-{type_label}"),
        label: addr.clone(),
        addr: addr.clone(),
        value_type: type_label.into(),
        value,
        file_path,
        updated_at: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0),
    };
    let _ = crate::patches::upsert_patch_entry(patch_key, entry);
    Ok(())
}

#[tauri::command]
pub fn set_frozen(
    app: tauri::State<'_, AppMemory>,
    addr: String,
    frozen: bool,
    value: Option<f64>,
    value_type: Option<String>,
) -> Result<(), String> {
    let address = parse_addr(&addr)?;
    let mut guard = state(&app).lock();
    let session = guard.as_mut().ok_or("Нет активной сессии")?;
    if frozen {
        let ty = if let Some(t) = value_type {
            ValueTypeArg(t).parse()?
        } else {
            session.value_type
        };
        let v = match value {
            Some(v) => v,
            None => session.read_value(address, ty)?,
        };
        session.frozen.insert(
            address,
            FreezeEntry {
                value: v,
                value_type: ty,
            },
        );
        session.write_value(address, ty, v)?;
    } else {
        session.frozen.remove(&address);
    }
    Ok(())
}

#[tauri::command]
pub fn list_frozen(app: tauri::State<'_, AppMemory>) -> Result<Vec<FreezeInfo>, String> {
    let guard = state(&app).lock();
    let session = guard.as_ref().ok_or("Нет активной сессии")?;
    Ok(session
        .frozen
        .iter()
        .map(|(addr, e)| FreezeInfo {
            addr: fmt_addr(*addr),
            value: e.value,
            value_type: e.value_type.as_str().into(),
        })
        .collect())
}

#[tauri::command]
pub fn read_memory(
    app: tauri::State<'_, AppMemory>,
    addr: String,
    length: Option<usize>,
) -> Result<MemoryDump, String> {
    let address = parse_addr(&addr)?;
    let guard = state(&app).lock();
    let session = guard.as_ref().ok_or("Нет активной сессии")?;
    session.read_dump(address, length.unwrap_or(256))
}

#[tauri::command]
pub fn memory_stats(app: tauri::State<'_, AppMemory>) -> Result<StatsInfo, String> {
    let guard = state(&app).lock();
    let session = guard.as_ref().ok_or("Нет активной сессии")?;
    Ok(StatsInfo {
        regions: session.last_regions,
        hit_count: session.hits.len(),
        frozen_count: session.frozen.len(),
        bytes_scanned: session.last_bytes,
        kind: session.kind().into(),
    })
}

#[tauri::command]
pub fn save_attached_file(app: tauri::State<'_, AppMemory>) -> Result<(), String> {
    let mut guard = state(&app).lock();
    let session = guard.as_mut().ok_or("Нет активной сессии")?;
    session.save_file()
}
