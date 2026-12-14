use crate::orb_native;
use std::sync::OnceLock;
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, WPARAM};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, TerminateProcess, PROCESS_TERMINATE,
};
use windows::Win32::UI::Shell::{SHCNE_UPDATEITEM, SHCNF_PATHW, SHChangeNotify};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateIcon, ShowWindow, GCLP_HICON, GCLP_HICONSM, HICON, ICON_BIG, ICON_SMALL, ICON_SMALL2,
    SendMessageW, SetClassLongPtrW, SW_HIDE, SW_SHOW, WM_SETICON,
};

struct TaskbarIcons {
    big: HICON,
    small: HICON,
}

fn hicon_from_png(bytes: &[u8]) -> Result<HICON, String> {
    let img = image::load_from_memory(bytes).map_err(|e| e.to_string())?;
    let rgba_img = img.to_rgba8();
    let width = rgba_img.width() as i32;
    let height = rgba_img.height() as i32;
    let mut bgra = rgba_img.into_raw();
    let mut and_mask = Vec::with_capacity(bgra.len() / 4);
    for px in bgra.chunks_exact_mut(4) {
        and_mask.push(px[3].wrapping_sub(u8::MAX));
        px.swap(0, 2);
    }
    unsafe {
        CreateIcon(
            None,
            width,
            height,
            1,
            32,
            and_mask.as_ptr(),
            bgra.as_ptr(),
        )
    }
    .map_err(|e| e.to_string())
}

fn taskbar_icons() -> Option<TaskbarIcons> {
    static SLOT: OnceLock<Option<(isize, isize)>> = OnceLock::new();
    let pair = (*SLOT.get_or_init(|| {
        let big = hicon_from_png(include_bytes!("../icons/128x128.png")).ok()?;
        let small = hicon_from_png(include_bytes!("../icons/32x32.png")).ok()?;
        Some((big.0 as isize, small.0 as isize))
    }))?;
    Some(TaskbarIcons {
        big: HICON(pair.0 as *mut _),
        small: HICON(pair.1 as *mut _),
    })
}

fn hwnd_of(win: &WebviewWindow) -> Option<HWND> {
    let raw = win.hwnd().ok()?;
    let addr = raw.0 as usize;
    Some(HWND(addr as _))
}

fn force_hide_native(hwnd: HWND) {
    unsafe {
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
}

fn force_show_native(hwnd: HWND) {
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
    }
}

/// Убить другие запущенные копии того же .exe (кроме текущего PID).
pub fn terminate_other_yofu_instances() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let Some(name) = exe.file_name().and_then(|n| n.to_str()) else {
        return;
    };
    let name_l = name.to_ascii_lowercase();
    let self_pid = unsafe { GetCurrentProcessId() };

    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return;
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if Process32FirstW(snap, &mut entry).is_ok() {
            loop {
                let pid = entry.th32ProcessID;
                if pid != 0 && pid != self_pid {
                    let exe_name = String::from_utf16_lossy(
                        &entry.szExeFile[..entry
                            .szExeFile
                            .iter()
                            .position(|&c| c == 0)
                            .unwrap_or(entry.szExeFile.len())],
                    );
                    if exe_name.to_ascii_lowercase() == name_l {
                        if let Ok(h) = OpenProcess(PROCESS_TERMINATE, false, pid) {
                            let _ = TerminateProcess(h, 1);
                            let _ = CloseHandle(h);
                            eprintln!("[YOFU] terminated stale instance pid={pid} ({exe_name})");
                        }
                    }
                }
                if Process32NextW(snap, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
    }
}

fn notify_exe_icon() {
    static ONCE: OnceLock<()> = OnceLock::new();
    ONCE.get_or_init(|| {
        let Ok(path) = std::env::current_exe() else {
            return;
        };
        let wide: Vec<u16> = std::os::windows::ffi::OsStrExt::encode_wide(path.as_os_str())
            .chain(std::iter::once(0))
            .collect();
        unsafe {
            SHChangeNotify(
                SHCNE_UPDATEITEM,
                SHCNF_PATHW,
                Some(wide.as_ptr() as *const _),
                None,
            );
        }
    });
}

/// Панель задач Windows показывает ICON_BIG / класс окна, а не иконку Orb.
pub fn install_app_icon(app: &AppHandle) {
    let Some(icons) = taskbar_icons() else {
        return;
    };
    for (_, win) in app.webview_windows() {
        let Some(hwnd) = hwnd_of(&win) else {
            continue;
        };
        unsafe {
            SetClassLongPtrW(hwnd, GCLP_HICON, icons.big.0 as isize);
            SetClassLongPtrW(hwnd, GCLP_HICONSM, icons.small.0 as isize);
            SendMessageW(
                hwnd,
                WM_SETICON,
                WPARAM(ICON_BIG as usize),
                LPARAM(icons.big.0 as isize),
            );
            SendMessageW(
                hwnd,
                WM_SETICON,
                WPARAM(ICON_SMALL as usize),
                LPARAM(icons.small.0 as isize),
            );
            SendMessageW(
                hwnd,
                WM_SETICON,
                WPARAM(ICON_SMALL2 as usize),
                LPARAM(icons.small.0 as isize),
            );
        }
    }
    notify_exe_icon();
}

fn main_window(app: &AppHandle) -> Result<WebviewWindow, String> {
    app.get_webview_window("main")
        .ok_or_else(|| "Главное окно не найдено".into())
}

#[tauri::command]
pub fn set_always_on_top(app: AppHandle, enabled: bool) -> Result<(), String> {
    main_window(&app)?
        .set_always_on_top(enabled)
        .map_err(|e| format!("always_on_top: {e}"))
}

#[tauri::command]
pub fn set_decorations(app: AppHandle, decorations: bool) -> Result<(), String> {
    main_window(&app)?
        .set_decorations(decorations)
        .map_err(|e| format!("decorations: {e}"))
}

#[tauri::command]
pub fn show_orb_on_game(app: AppHandle, pid: u32, _accent: String) -> Result<(), String> {
    // На экране только native Orb: main + panel спрятаны.
    hide_main(app.clone())?;
    let _ = hide_panel_window(app.clone());
    orb_native::show_native_orb(pid)
}

#[tauri::command]
pub fn hide_orb_window(_app: AppHandle) -> Result<(), String> {
    orb_native::hide_native_orb()
}

#[tauri::command]
pub fn close_orb_window(app: AppHandle) -> Result<(), String> {
    hide_orb_window(app)
}

#[tauri::command]
pub fn orb_open_panel(app: AppHandle) -> Result<(), String> {
    // Клик по Orb: шар скрыт, панель поверх игры.
    orb_native::mark_panel_open();
    show_panel_near_orb_inner(&app)
}

/// Открыть panel рядом с Orb. Orb уже должен быть скрыт (взаимоисключение).
pub fn show_panel_near_orb_inner(app: &AppHandle) -> Result<(), String> {
    orb_native::mark_panel_open();

    let (ox, oy) = orb_native::orb_screen_pos();
    let pw = 920i32;
    let ph = 640i32;
    // панель «растёт» к Orb: правый нижний угол у Orb
    let x = (ox - pw + 40).max(8);
    let y = (oy - ph + 40).max(8);

    if let Some(existing) = app.get_webview_window("panel") {
        existing
            .set_size(tauri::Size::Physical(PhysicalSize {
                width: pw as u32,
                height: ph as u32,
            }))
            .map_err(|e| e.to_string())?;
        existing
            .set_position(tauri::Position::Physical(PhysicalPosition { x, y }))
            .map_err(|e| e.to_string())?;
        existing.set_always_on_top(true).map_err(|e| e.to_string())?;
        existing.show().map_err(|e| e.to_string())?;
        existing.set_focus().ok();
        // PanelShell подтянет сессию из Rust по этому событию.
        let _ = app.emit("yofu://panel-open", ());
        return Ok(());
    }

    let win = WebviewWindowBuilder::new(app, "panel", WebviewUrl::App("index.html".into()))
        .title("YOFU")
        .decorations(false)
        .transparent(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(true)
        .focused(true)
        .visible(false)
        .inner_size(pw as f64, ph as f64)
        .build()
        .map_err(|e| format!("panel window: {e}"))?;

    win.set_position(tauri::Position::Physical(PhysicalPosition { x, y }))
        .map_err(|e| e.to_string())?;
    win.set_size(tauri::Size::Physical(PhysicalSize {
        width: pw as u32,
        height: ph as u32,
    }))
    .map_err(|e| e.to_string())?;
    win.set_always_on_top(true).map_err(|e| e.to_string())?;
    win.show().map_err(|e| e.to_string())?;
    win.set_focus().ok();
    let _ = app.emit("yofu://panel-open", ());
    Ok(())
}

#[tauri::command]
pub fn show_panel_near_orb(app: AppHandle) -> Result<(), String> {
    orb_native::mark_panel_open();
    show_panel_near_orb_inner(&app)
}

#[tauri::command]
pub fn hide_panel_window(app: AppHandle) -> Result<(), String> {
    if let Some(win) = app.get_webview_window("panel") {
        win.hide().map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Свернуть панель → снова только нативный ORB (SW_SHOWNA).
#[tauri::command]
pub fn collapse_panel_to_orb(app: AppHandle) -> Result<(), String> {
    hide_panel_window(app.clone())?;
    let _ = hide_main(app.clone());
    orb_native::mark_panel_closed();
    let _ = app.emit("yofu://panel-close", ());
    Ok(())
}

/// Во время планового рестарта игры: panel+main скрыты, нативный ORB жив и видим.
pub fn keep_orb_only_during_restart(app: &AppHandle) {
    let _ = hide_panel_window(app.clone());
    let _ = hide_main(app.clone());
    // Не уничтожаем HWND — панель свёрнута, шар снова можно показывать.
    orb_native::mark_panel_closed();
}

#[tauri::command]
pub fn enter_game_overlay(app: AppHandle, pid: u32) -> Result<(), String> {
    show_orb_on_game(app, pid, "#ff4fa3".into())
}

#[tauri::command]
pub fn expand_game_overlay(app: AppHandle, _pid: u32) -> Result<(), String> {
    orb_open_panel(app)
}

#[tauri::command]
pub fn enter_overlay_mode(app: AppHandle) -> Result<(), String> {
    main_window(&app)?
        .set_always_on_top(true)
        .map_err(|e| format!("always_on_top: {e}"))
}

#[tauri::command]
pub fn enter_studio_mode(app: AppHandle) -> Result<(), String> {
    let _ = orb_native::hide_native_orb();
    let _ = hide_panel_window(app.clone());
    let win = main_window(&app)?;
    win.set_always_on_top(false)
        .map_err(|e| format!("always_on_top: {e}"))?;
    win.set_size(tauri::Size::Logical(tauri::LogicalSize {
        width: 1280.0,
        height: 800.0,
    }))
    .map_err(|e| format!("size: {e}"))?;
    let _ = win.center();
    if let Some(hwnd) = hwnd_of(&win) {
        force_show_native(hwnd);
    }
    win.show().map_err(|e| e.to_string())?;
    win.set_focus().ok();
    Ok(())
}

#[tauri::command]
pub fn show_main(app: AppHandle) -> Result<(), String> {
    let win = main_window(&app)?;
    if let Some(hwnd) = hwnd_of(&win) {
        force_show_native(hwnd);
    }
    win.show().map_err(|e| e.to_string())?;
    win.set_focus().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn hide_main(app: AppHandle) -> Result<(), String> {
    // Tauri hide() + WinAPI SW_HIDE — иначе HWND "Tauri Window" остаётся visible.
    let mut hidden = false;
    if let Some(main) = app.get_webview_window("main") {
        main.hide().map_err(|e| format!("hide main: {e}"))?;
        if let Some(h) = hwnd_of(&main) {
            force_hide_native(h);
        }
        hidden = true;
    }
    for (label, win) in app.webview_windows() {
        if label == "main" || label == "panel" {
            continue;
        }
        let _ = win.hide();
        if let Some(hwnd) = hwnd_of(&win) {
            force_hide_native(hwnd);
        }
        hidden = true;
    }
    if !hidden {
        return Err("Окно main не найдено для hide()".into());
    }
    Ok(())
}
