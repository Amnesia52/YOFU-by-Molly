//! Unity Mono inspector bridge → sidecar UnityMonoInspector (Mono.Cecil, read-only).

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnityDetectDto {
    pub found: bool,
    #[serde(default)]
    pub backend: String,
    pub exe_directory: Option<String>,
    pub data_directory: Option<String>,
    pub assembly_path: Option<String>,
    pub message: String,
    #[serde(default)]
    pub il2_cpp_pending: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnityFieldDto {
    pub namespace: String,
    pub class_name: String,
    pub field_name: String,
    pub field_type: String,
    pub is_static: bool,
    pub field_offset: i32,
    /// TypeDef metadata token (0x02xxxxxx) для mono_class_get
    #[serde(default)]
    pub metadata_token: u32,
    #[serde(default)]
    pub full_class_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnityClassDto {
    pub namespace: String,
    pub class_name: String,
    #[serde(default)]
    pub metadata_token: u32,
    pub fields: Vec<UnityFieldDto>,
    #[serde(default)]
    pub full_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnityInspectDto {
    pub detect: UnityDetectDto,
    #[serde(default)]
    pub class_count: usize,
    #[serde(default)]
    pub field_count: usize,
    #[serde(default)]
    pub classes: Vec<UnityClassDto>,
    #[serde(default)]
    pub fields: Vec<UnityFieldDto>,
}

#[derive(Default)]
struct Cache {
    assembly_path: Option<String>,
    classes: Vec<UnityClassDto>,
    fields: Vec<UnityFieldDto>,
}

fn cache() -> &'static Mutex<Cache> {
    static C: OnceLock<Mutex<Cache>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(Cache::default()))
}

fn inspector_exe() -> Result<PathBuf, String> {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let candidates = [
        manifest.join("binaries/unity-mono-inspector/UnityMonoInspector.exe"),
        manifest.join("../UnityMonoInspector/bin/Release/net8.0/win-x64/UnityMonoInspector.exe"),
        manifest.join("../UnityMonoInspector/bin/Release/net8.0/UnityMonoInspector.exe"),
    ];
    for c in candidates {
        if c.is_file() {
            return Ok(c);
        }
    }
    Err(
        "UnityMonoInspector.exe не найден. Соберите: cd UnityMonoInspector && dotnet publish -c Release -r win-x64 -o src-tauri/binaries/unity-mono-inspector"
            .into(),
    )
}

fn run_inspector(args: &[&str]) -> Result<Value, String> {
    let exe = inspector_exe()?;
    let out = Command::new(&exe)
        .args(args)
        .output()
        .map_err(|e| format!("Запуск UnityMonoInspector: {e}"))?;
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if stdout.is_empty() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!(
            "UnityMonoInspector пустой ответ (exit {}). {}",
            out.status.code().unwrap_or(-1),
            err.trim()
        ));
    }
    let v: Value = serde_json::from_str(&stdout)
        .map_err(|e| format!("JSON от UnityMonoInspector: {e}\n{stdout}"))?;
    if let Some(err) = v.get("error").and_then(|x| x.as_str()) {
        return Err(err.to_string());
    }
    Ok(v)
}

fn resolve_exe_directory(pid: Option<u32>, path_hint: Option<&str>) -> Result<String, String> {
    if let Some(hint) = path_hint.map(str::trim).filter(|s| !s.is_empty()) {
        let p = PathBuf::from(hint);
        if p.is_dir() {
            return Ok(p.display().to_string());
        }
        if p.is_file() {
            if let Some(parent) = p.parent() {
                return Ok(parent.display().to_string());
            }
        }
    }
    if let Some(pid) = pid.filter(|&p| p != 0) {
        if let Ok(exe) = crate::process::exe_path_for_pid(pid) {
            if let Some(parent) = Path::new(&exe).parent() {
                return Ok(parent.display().to_string());
            }
        }
    }
    Err("Укажите папку игры или подключите процесс Unity".into())
}

fn parse_detect(v: &Value) -> Result<UnityDetectDto, String> {
    // detect command returns the object directly; detect-parse nests under "detect"
    let node = v.get("detect").unwrap_or(v);
    serde_json::from_value(node.clone()).map_err(|e| format!("detect DTO: {e}"))
}

#[tauri::command]
pub fn unity_mono_detect(
    pid: Option<u32>,
    path_hint: Option<String>,
) -> Result<UnityDetectDto, String> {
    let dir = resolve_exe_directory(pid, path_hint.as_deref())?;
    let v = run_inspector(&["detect", &dir])?;
    parse_detect(&v)
}

#[tauri::command]
pub async fn unity_mono_parse(assembly_path: String) -> Result<UnityInspectDto, String> {
    let path = assembly_path.clone();
    let v = tauri::async_runtime::spawn_blocking(move || run_inspector(&["parse", &path]))
        .await
        .map_err(|e| format!("join: {e}"))??;

    let classes: Vec<UnityClassDto> = serde_json::from_value(
        v.get("classes")
            .cloned()
            .unwrap_or_else(|| Value::Array(vec![])),
    )
    .unwrap_or_default();

    let fields: Vec<UnityFieldDto> = classes.iter().flat_map(|c| c.fields.clone()).collect();
    {
        let mut g = cache().lock();
        g.assembly_path = Some(assembly_path.clone());
        g.classes = classes.clone();
        g.fields = fields.clone();
    }

    Ok(UnityInspectDto {
        detect: UnityDetectDto {
            found: true,
            backend: "mono".into(),
            exe_directory: None,
            data_directory: None,
            assembly_path: Some(assembly_path),
            message: format!(
                "Разобрано классов: {}, полей: {}",
                classes.len(),
                fields.len()
            ),
            il2_cpp_pending: false,
        },
        class_count: classes.len(),
        field_count: fields.len(),
        classes,
        fields,
    })
}

#[tauri::command]
pub async fn unity_mono_search(
    assembly_path: Option<String>,
    query: Option<String>,
) -> Result<Vec<UnityFieldDto>, String> {
    let q = query.unwrap_or_default();
    // если assembly задан — SearchFields через sidecar (с учётом ranking)
    if let Some(path) = assembly_path.filter(|s| !s.is_empty()) {
        let path2 = path.clone();
        let q2 = q.clone();
        let v = tauri::async_runtime::spawn_blocking(move || {
            run_inspector(&["search", &path2, &q2])
        })
        .await
        .map_err(|e| format!("join: {e}"))??;
        let fields: Vec<UnityFieldDto> = serde_json::from_value(
            v.get("fields")
                .cloned()
                .unwrap_or_else(|| Value::Array(vec![])),
        )
        .unwrap_or_default();
        return Ok(fields);
    }

    // иначе фильтр по кэшу (после parse/inspect)
    let g = cache().lock();
    if g.fields.is_empty() {
        return Err("Сначала выполните Detect + Parse Assembly-CSharp.dll".into());
    }
    let q_lower = q.to_ascii_lowercase();
    let mut scored: Vec<(i32, &UnityFieldDto)> = g
        .fields
        .iter()
        .filter(|f| {
            if q_lower.is_empty() {
                return true;
            }
            f.class_name.to_ascii_lowercase().contains(&q_lower)
                || f.field_name.to_ascii_lowercase().contains(&q_lower)
                || f.namespace.to_ascii_lowercase().contains(&q_lower)
        })
        .map(|f| (hot_score(&f.class_name) + hot_score(&f.field_name), f))
        .collect();
    scored.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| {
                a.1.class_name
                    .to_ascii_lowercase()
                    .cmp(&b.1.class_name.to_ascii_lowercase())
            })
            .then_with(|| {
                a.1.field_name
                    .to_ascii_lowercase()
                    .cmp(&b.1.field_name.to_ascii_lowercase())
            })
    });
    Ok(scored.into_iter().map(|(_, f)| f.clone()).collect())
}

fn hot_score(name: &str) -> i32 {
    const KW: &[&str] = &[
        "player", "game", "data", "stats", "money", "gold", "save", "manager", "inventory",
    ];
    let lower = name.to_ascii_lowercase();
    KW.iter().filter(|k| lower.contains(*k)).count() as i32 * 10
}

#[tauri::command]
pub async fn unity_mono_inspect(
    pid: Option<u32>,
    path_hint: Option<String>,
    query: Option<String>,
) -> Result<UnityInspectDto, String> {
    let dir = resolve_exe_directory(pid, path_hint.as_deref())?;
    let q = query.unwrap_or_default();
    let v = tauri::async_runtime::spawn_blocking(move || {
        run_inspector(&["detect-parse", &dir, &q])
    })
    .await
    .map_err(|e| format!("join: {e}"))??;

    let detect = parse_detect(&v)?;
    let classes: Vec<UnityClassDto> = serde_json::from_value(
        v.get("classes")
            .cloned()
            .unwrap_or_else(|| Value::Array(vec![])),
    )
    .unwrap_or_default();
    let fields: Vec<UnityFieldDto> = serde_json::from_value(
        v.get("fields")
            .cloned()
            .unwrap_or_else(|| Value::Array(vec![])),
    )
    .unwrap_or_default();
    let class_count = v
        .get("classCount")
        .and_then(|x| x.as_u64())
        .unwrap_or(classes.len() as u64) as usize;
    let field_count = v
        .get("fieldCount")
        .and_then(|x| x.as_u64())
        .unwrap_or(fields.len() as u64) as usize;

    {
        let mut g = cache().lock();
        g.assembly_path = detect.assembly_path.clone();
        g.classes = classes.clone();
        g.fields = if fields.is_empty() {
            classes.iter().flat_map(|c| c.fields.clone()).collect()
        } else {
            fields.clone()
        };
    }

    Ok(UnityInspectDto {
        detect,
        class_count,
        field_count,
        classes,
        fields,
    })
}
