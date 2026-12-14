use base64::{engine::general_purpose::STANDARD as B64, Engine};
use serde::Serialize;
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileMeta {
    pub path: String,
    pub name: String,
    pub size: u64,
}

fn path_from(s: &str) -> Result<PathBuf, String> {
    let p = PathBuf::from(s);
    if p.as_os_str().is_empty() {
        return Err("Пустой путь".into());
    }
    Ok(p)
}

#[tauri::command]
pub fn file_meta(path: String) -> Result<FileMeta, String> {
    let p = path_from(&path)?;
    let meta = fs::metadata(&p).map_err(|e| format!("Не удалось прочитать файл: {e}"))?;
    let name = p
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| path.clone());
    Ok(FileMeta {
        path,
        name,
        size: meta.len(),
    })
}

/// Читает файл как base64 — удобно для бинарных сейвов одиночных игр.
#[tauri::command]
pub fn read_file_b64(path: String) -> Result<String, String> {
    let bytes = fs::read(path_from(&path)?).map_err(|e| format!("Чтение: {e}"))?;
    Ok(B64.encode(bytes))
}

#[tauri::command]
pub fn write_file_b64(path: String, data_b64: String) -> Result<(), String> {
    let bytes = B64
        .decode(data_b64.trim())
        .map_err(|e| format!("Некорректные данные: {e}"))?;
    fs::write(path_from(&path)?, bytes).map_err(|e| format!("Запись: {e}"))
}

#[tauri::command]
pub fn read_text_file(path: String) -> Result<String, String> {
    fs::read_to_string(path_from(&path)?).map_err(|e| format!("Чтение текста: {e}"))
}

#[tauri::command]
pub fn write_text_file(path: String, contents: String) -> Result<(), String> {
    fs::write(path_from(&path)?, contents).map_err(|e| format!("Запись текста: {e}"))
}
