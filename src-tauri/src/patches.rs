use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PatchEntry {
    pub id: String,
    pub label: String,
    pub addr: String,
    #[serde(rename = "type")]
    pub value_type: String,
    pub value: f64,
    /// Если патч для файла сейва — байтовый offset (= addr для file-сессии)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_path: Option<String>,
    pub updated_at: u64,
}

fn patch_dir() -> Result<PathBuf, String> {
    let base = dirs::data_dir().ok_or("Нет папки данных")?;
    let dir = base.join("YOFU").join("patches");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

fn safe(key: &str) -> String {
    key.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

fn path_for(key: &str) -> Result<PathBuf, String> {
    Ok(patch_dir()?.join(format!("{}.json", safe(key))))
}

#[tauri::command]
pub fn load_patch(key: String) -> Result<Vec<PatchEntry>, String> {
    let p = path_for(&key)?;
    if !p.exists() {
        return Ok(vec![]);
    }
    let raw = fs::read_to_string(p).map_err(|e| e.to_string())?;
    serde_json::from_str(&raw).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn save_patch(key: String, entries: Vec<PatchEntry>) -> Result<(), String> {
    let p = path_for(&key)?;
    let raw = serde_json::to_string_pretty(&entries).map_err(|e| e.to_string())?;
    fs::write(p, raw).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn upsert_patch_entry(key: String, entry: PatchEntry) -> Result<Vec<PatchEntry>, String> {
    let mut list = load_patch(key.clone())?;
    list.retain(|e| e.addr != entry.addr);
    list.insert(0, entry);
    save_patch(key, list.clone())?;
    Ok(list)
}

/// Вшить значение в файл игры/сейва по offset (hex addr как offset).
#[tauri::command]
pub fn patch_file_bytes(
    file_path: String,
    offset_hex: String,
    value: f64,
    value_type: String,
) -> Result<(), String> {
    let ty = match value_type.as_str() {
        "byte" | "int8" => 0,
        "int16" | "short" => 1,
        "int" | "int32" | "4bytes" => 2,
        "int64" | "8bytes" => 3,
        "float" => 4,
        "double" => 5,
        _ => return Err(format!("Тип: {value_type}")),
    };
    let t = offset_hex.trim().trim_start_matches("0x").trim_start_matches("0X");
    let offset = u64::from_str_radix(t, 16).map_err(|_| format!("Адрес: {offset_hex}"))? as usize;

    let bytes = match ty {
        0 => vec![(value.round() as i64).clamp(0, 255) as u8],
        1 => (value.round() as i16).to_le_bytes().to_vec(),
        2 => (value.round() as i32).to_le_bytes().to_vec(),
        3 => (value.round() as i64).to_le_bytes().to_vec(),
        4 => (value as f32).to_le_bytes().to_vec(),
        5 => value.to_le_bytes().to_vec(),
        _ => unreachable!(),
    };

    let mut data = fs::read(&file_path).map_err(|e| format!("Чтение файла: {e}"))?;
    let end = offset.saturating_add(bytes.len());
    if end > data.len() {
        return Err(format!(
            "Offset 0x{offset:X} выходит за размер файла ({})",
            data.len()
        ));
    }
    data[offset..end].copy_from_slice(&bytes);
    fs::write(&file_path, data).map_err(|e| format!("Запись файла: {e}"))?;
    Ok(())
}
