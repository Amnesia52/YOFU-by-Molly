//! Быстрый автодетект движка: только корень exe + узкий список маркеров, затем DLL процесса.

use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum EngineKind {
    Renpy,
    RpgMaker,
    Web,
    Unity,
    Unreal,
    Godot,
    Native,
}

impl EngineKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Renpy => "renpy",
            Self::RpgMaker => "rpgmaker",
            Self::Web => "web",
            Self::Unity => "unity",
            Self::Unreal => "unreal",
            Self::Godot => "godot",
            Self::Native => "native",
        }
    }

    /// Какой модуль хаба открыть.
    pub fn hub_module(self) -> &'static str {
        match self {
            Self::Renpy => "renpy",
            Self::RpgMaker | Self::Web => "webjson",
            Self::Unity => "unity",
            Self::Unreal | Self::Godot | Self::Native => "yofu",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Renpy => "Ren'Py",
            Self::RpgMaker => "RPG Maker MV/MZ",
            Self::Web => "Electron / NW.js / HTML5",
            Self::Unity => "Unity",
            Self::Unreal => "Unreal Engine",
            Self::Godot => "Godot",
            Self::Native => "Native / Unknown",
        }
    }

    pub fn tool_hint(self) -> &'static str {
        match self {
            Self::Renpy => "Ren'Py Bridge",
            Self::RpgMaker => "Web Inspector · RPG Maker",
            Self::Web => "Web Inspector · CDP / JSON",
            Self::Unity => "Unity Dumper",
            Self::Unreal => "Native Scanner + AOB",
            Self::Godot => "Native Scanner",
            Self::Native => "Классический сканер памяти",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineDetectResult {
    pub engine: String,
    pub hub_module: String,
    pub label: String,
    pub tool: String,
    pub confidence: String,
    pub source: String,
    pub markers: Vec<String>,
    pub modules: Vec<String>,
    pub root: Option<String>,
    pub message: String,
}

fn is_file(root: &Path, rel: &str) -> bool {
    root.join(rel).is_file()
}

fn is_dir(root: &Path, rel: &str) -> bool {
    root.join(rel).is_dir()
}

fn root_has_ext(root: &Path, ext: &str) -> bool {
    let Ok(rd) = fs::read_dir(root) else {
        return false;
    };
    rd.filter_map(|e| e.ok()).take(80).any(|e| {
        e.path()
            .extension()
            .and_then(|x| x.to_str())
            .map(|x| x.eq_ignore_ascii_case(ext))
            .unwrap_or(false)
    })
}

fn root_data_folder(root: &Path) -> bool {
    let Ok(rd) = fs::read_dir(root) else {
        return false;
    };
    rd.filter_map(|e| e.ok()).take(60).any(|e| {
        let name = e.file_name().to_string_lossy().to_ascii_lowercase();
        e.file_type().map(|t| t.is_dir()).unwrap_or(false) && name.ends_with("_data")
    })
}

fn www_has_json(root: &Path) -> bool {
    let www = root.join("www");
    if !www.is_dir() {
        return false;
    }
    let Ok(rd) = fs::read_dir(&www) else {
        return false;
    };
    rd.filter_map(|e| e.ok()).take(40).any(|e| {
        e.path()
            .extension()
            .and_then(|x| x.to_str())
            .map(|x| x.eq_ignore_ascii_case("json"))
            .unwrap_or(false)
    })
}

/// Шаг 1: маркеры в корне exe (+ пара фиксированных подпутей). Без рекурсии.
pub fn detect_from_folder(root: &Path) -> Option<(EngineKind, Vec<String>)> {
    let mut m = Vec::new();

    if (is_dir(root, "renpy") && is_dir(root, "game")) || is_file(root, "renpy.exe") {
        if is_dir(root, "renpy") {
            m.push("renpy/".into());
        }
        if is_dir(root, "game") {
            m.push("game/".into());
        }
        if is_file(root, "renpy.exe") {
            m.push("renpy.exe".into());
        }
        return Some((EngineKind::Renpy, m));
    }

    if is_file(root, "www/js/rpg_core.js") {
        m.push("www/js/rpg_core.js".into());
        return Some((EngineKind::RpgMaker, m));
    }
    if is_file(root, "js/rmmz_core.js") {
        m.push("js/rmmz_core.js".into());
        return Some((EngineKind::RpgMaker, m));
    }
    if is_file(root, "js/rpg_core.js") {
        m.push("js/rpg_core.js".into());
        return Some((EngineKind::RpgMaker, m));
    }

    if is_file(root, "nw.dll") {
        m.push("nw.dll".into());
        return Some((EngineKind::Web, m));
    }
    if is_file(root, "resources/app.asar") {
        m.push("resources/app.asar".into());
        return Some((EngineKind::Web, m));
    }
    if is_file(root, "icudtl.dat")
        && (is_file(root, "package.json") || is_dir(root, "resources") || is_dir(root, "www"))
    {
        m.push("icudtl.dat".into());
        return Some((EngineKind::Web, m));
    }
    if is_dir(root, "www") && www_has_json(root) {
        m.push("www/*.json".into());
        return Some((EngineKind::Web, m));
    }

    if is_file(root, "UnityPlayer.dll") || root_data_folder(root) {
        if is_file(root, "UnityPlayer.dll") {
            m.push("UnityPlayer.dll".into());
        }
        if root_data_folder(root) {
            m.push("*_Data/".into());
        }
        if is_file(root, "GameAssembly.dll") {
            m.push("GameAssembly.dll".into());
        }
        // Assembly-CSharp.dll лежит в *_Data/Managed — проверяем только один уровень *_Data
        if let Ok(rd) = fs::read_dir(root) {
            for e in rd.filter_map(|x| x.ok()).take(40) {
                let p = e.path();
                let name = e.file_name().to_string_lossy().to_ascii_lowercase();
                if p.is_dir() && name.ends_with("_data") {
                    if p.join("Managed").join("Assembly-CSharp.dll").is_file() {
                        m.push("Managed/Assembly-CSharp.dll".into());
                    }
                    if p.join("il2cpp_data").is_dir() {
                        m.push("il2cpp_data/".into());
                    }
                    break;
                }
            }
        }
        return Some((EngineKind::Unity, m));
    }

    if is_dir(root, "Engine") && is_dir(root, "Engine/Binaries/Win64") {
        m.push("Engine/Binaries/Win64/".into());
        return Some((EngineKind::Unreal, m));
    }
    // Shipping exe рядом
    if let Ok(rd) = fs::read_dir(root) {
        let shipping = rd.filter_map(|e| e.ok()).take(40).any(|e| {
            e.file_name()
                .to_string_lossy()
                .to_ascii_lowercase()
                .contains("-win64-shipping.exe")
        });
        if shipping && (is_dir(root, "Engine") || is_dir(root, "Engine/Binaries")) {
            m.push("*-Win64-Shipping.exe".into());
            return Some((EngineKind::Unreal, m));
        }
    }

    if root_has_ext(root, "pck") {
        m.push("*.pck".into());
        return Some((EngineKind::Godot, m));
    }

    None
}

fn find_game_root(start: &Path) -> PathBuf {
    if start.is_file() {
        start.parent().unwrap_or(start).to_path_buf()
    } else {
        start.to_path_buf()
    }
}

/// Шаг 2: DLL внутри процесса (если папка пустая / упакована).
pub fn list_process_modules(pid: u32) -> Vec<String> {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, Module32FirstW, Module32NextW, MODULEENTRY32W,
            TH32CS_SNAPMODULE, TH32CS_SNAPMODULE32,
        };

        let mut out = Vec::new();
        unsafe {
            let snap = match CreateToolhelp32Snapshot(TH32CS_SNAPMODULE | TH32CS_SNAPMODULE32, pid) {
                Ok(h) => h,
                Err(_) => return out,
            };
            let mut entry = MODULEENTRY32W {
                dwSize: std::mem::size_of::<MODULEENTRY32W>() as u32,
                ..Default::default()
            };
            if Module32FirstW(snap, &mut entry).is_ok() {
                loop {
                    let name = String::from_utf16_lossy(
                        &entry.szModule[..entry
                            .szModule
                            .iter()
                            .position(|&c| c == 0)
                            .unwrap_or(entry.szModule.len())],
                    )
                    .to_ascii_lowercase();
                    if !name.is_empty() {
                        out.push(name);
                    }
                    if out.len() > 400 {
                        break;
                    }
                    if Module32NextW(snap, &mut entry).is_err() {
                        break;
                    }
                }
            }
            let _ = CloseHandle(snap);
        }
        out
    }
    #[cfg(not(windows))]
    {
        let _ = pid;
        Vec::new()
    }
}

fn detect_from_modules(mods: &[String]) -> Option<(EngineKind, Vec<String>)> {
    let has = |n: &str| mods.iter().any(|m| m == n || m.ends_with(n));
    let has_prefix = |p: &str| mods.iter().any(|m| m.starts_with(p));

    let mut hit = Vec::new();

    if has("nw.dll") || has("libcef.dll") || has("libnode.dll") || has("chrome_elf.dll") {
        if has("nw.dll") {
            hit.push("nw.dll".into());
        }
        if has("libcef.dll") {
            hit.push("libcef.dll".into());
        }
        if has("chrome_elf.dll") {
            hit.push("chrome_elf.dll".into());
        }
        return Some((EngineKind::Web, hit));
    }

    if has_prefix("python3") || has("python27.dll") || has("python39.dll") || has("python310.dll") || has("python311.dll") || has("python312.dll")
    {
        // Ren'Py часто тянет python + lib/renpy
        hit.push("python*.dll".into());
        return Some((EngineKind::Renpy, hit));
    }

    if has("unityplayer.dll") || has("gameassembly.dll") || has("mono-2.0-bdwgc.dll") {
        if has("unityplayer.dll") {
            hit.push("UnityPlayer.dll".into());
        }
        if has("gameassembly.dll") {
            hit.push("GameAssembly.dll".into());
        }
        return Some((EngineKind::Unity, hit));
    }

    if mods.iter().any(|m| m.contains("ue4") || m.contains("ue5") || m.starts_with("unreal")) {
        hit.push("UE module".into());
        return Some((EngineKind::Unreal, hit));
    }

    if mods.iter().any(|m| m.contains("godot")) {
        hit.push("godot*.dll".into());
        return Some((EngineKind::Godot, hit));
    }

    None
}

fn pack(
    engine: EngineKind,
    markers: Vec<String>,
    modules: Vec<String>,
    root: Option<String>,
    source: &str,
    confidence: &str,
) -> EngineDetectResult {
    EngineDetectResult {
        message: format!(
            "{} · инструмент: {} ({})",
            engine.label(),
            engine.tool_hint(),
            source
        ),
        engine: engine.as_str().into(),
        hub_module: engine.hub_module().into(),
        label: engine.label().into(),
        tool: engine.tool_hint().into(),
        confidence: confidence.into(),
        source: source.into(),
        markers,
        modules,
        root,
    }
}

#[tauri::command]
pub fn detect_engine(pid: Option<u32>, path_hint: Option<String>) -> Result<EngineDetectResult, String> {
    let fg = crate::process::foreground_target();
    let effective_pid = pid
        .filter(|&p| {
            crate::process::exe_path_for_pid(p)
                .ok()
                .is_some_and(|e| !crate::process::is_blacklisted_path(&e))
        })
        .or_else(|| fg.as_ref().map(|t| t.pid));

    let mut root: Option<PathBuf> = None;
    if let Some(hint) = path_hint.filter(|s| !s.is_empty()) {
        if !crate::process::is_blacklisted_path(&hint) {
            root = Some(find_game_root(Path::new(&hint)));
        }
    }
    if root.is_none() {
        if let Some(pid) = effective_pid {
            if let Ok(exe) = crate::process::exe_path_for_pid(pid) {
                if !crate::process::is_blacklisted_path(&exe) {
                    root = Some(find_game_root(Path::new(&exe)));
                }
            }
        }
    }
    if root.as_ref().is_some_and(|r| {
        crate::process::is_blacklisted_path(&r.display().to_string())
    }) {
        root = None;
    }

    let mut modules = Vec::new();
    if let Some(pid) = effective_pid {
        modules = list_process_modules(pid);
    }

    // 1) файлы
    if let Some(ref r) = root {
        if let Some((eng, markers)) = detect_from_folder(r) {
            let interesting: Vec<String> = modules
                .iter()
                .filter(|m| {
                    m.contains("python")
                        || m.contains("nw")
                        || m.contains("cef")
                        || m.contains("unity")
                        || m.contains("gameassembly")
                        || m.contains("godot")
                        || m.contains("ue4")
                        || m.contains("ue5")
                })
                .cloned()
                .take(12)
                .collect();
            return Ok(pack(
                eng,
                markers,
                interesting,
                Some(r.display().to_string()),
                "folder",
                "high",
            ));
        }
    }

    // 2) модули процесса
    if let Some((eng, markers)) = detect_from_modules(&modules) {
        let interesting: Vec<String> = modules
            .iter()
            .filter(|m| {
                m.contains("python")
                    || m.contains("nw")
                    || m.contains("cef")
                    || m.contains("unity")
                    || m.contains("gameassembly")
                    || m.contains("chrome")
                    || m.contains("godot")
                    || m.contains("libnode")
            })
            .cloned()
            .take(16)
            .collect();
        return Ok(pack(
            eng,
            markers,
            interesting,
            root.map(|p| p.display().to_string()),
            "modules",
            "medium",
        ));
    }

    Ok(pack(
        EngineKind::Native,
        Vec::new(),
        modules.into_iter().take(8).collect(),
        root.map(|p| p.display().to_string()),
        "fallback",
        "low",
    ))
}
