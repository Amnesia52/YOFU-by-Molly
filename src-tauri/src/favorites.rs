use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Favorite {
    pub id: String,
    pub label: String,
    /// Hex-адрес, например "0x1A2B3C4D"
    pub addr: String,
    #[serde(rename = "type")]
    pub value_type: String,
    pub created_at: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_path: Option<String>,
}

fn store_dir() -> Result<PathBuf, String> {
    let base = dirs::data_dir().ok_or("Нет папки данных пользователя")?;
    let dir = base.join("YOFU").join("favorites");
    fs::create_dir_all(&dir).map_err(|e| format!("Создание папки: {e}"))?;
    Ok(dir)
}

fn safe_key(key: &str) -> String {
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

fn file_for(key: &str) -> Result<PathBuf, String> {
    Ok(store_dir()?.join(format!("{}.json", safe_key(key))))
}

#[tauri::command]
pub fn load_favorites(key: String) -> Result<Vec<Favorite>, String> {
    let path = file_for(&key)?;
    if !path.exists() {
        return Ok(vec![]);
    }
    let raw = fs::read_to_string(&path).map_err(|e| format!("Чтение избранного: {e}"))?;
    serde_json::from_str(&raw).map_err(|e| format!("JSON избранного: {e}"))
}

#[tauri::command]
pub fn save_favorites(key: String, items: Vec<Favorite>) -> Result<(), String> {
    let path = file_for(&key)?;
    let raw = serde_json::to_string_pretty(&items).map_err(|e| e.to_string())?;
    fs::write(path, raw).map_err(|e| format!("Сохранение избранного: {e}"))
}

#[tauri::command]
pub fn load_json(key: String) -> Result<serde_json::Value, String> {
    let dir = store_dir()?.parent().unwrap().to_path_buf();
    let path = dir.join(format!("{}.json", safe_key(&key)));
    if !path.exists() {
        return Ok(serde_json::Value::Null);
    }
    let raw = fs::read_to_string(path).map_err(|e| e.to_string())?;
    serde_json::from_str(&raw).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn save_json(key: String, value: serde_json::Value) -> Result<(), String> {
    let dir = store_dir()?.parent().unwrap().to_path_buf();
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(format!("{}.json", safe_key(&key)));
    let raw = serde_json::to_string_pretty(&value).map_err(|e| e.to_string())?;
    fs::write(path, raw).map_err(|e| e.to_string())
}
