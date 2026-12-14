//! Сглаженный layered Orb + drag; клик открывает панель рядом.

use crate::orb_bitmap::render_orb_bgra;
use crate::process::{find_process_hwnd, process_alive};
use parking_lot::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use tauri::{AppHandle, Emitter, Manager};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject,
    AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS,
    HBITMAP, HDC,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, FindWindowW, GetCursorPos,
    GetMessageW, GetWindowRect, IsWindow, LoadCursorW, PostMessageW, PostQuitMessage,
    RegisterClassExW, SetWindowPos, ShowWindow, TranslateMessage, UpdateLayeredWindow, CS_HREDRAW,
    CS_VREDRAW, HCURSOR, HWND_TOPMOST, IDC_HAND, MSG, SWP_NOACTIVATE, SWP_NOSIZE, SWP_SHOWWINDOW,
    SW_HIDE, SW_SHOWNOACTIVATE, ULW_ALPHA, WM_CLOSE, WM_DESTROY, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEMOVE, WM_USER, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

const ORB_SIZE: i32 = 128;
const ORB_PX: u32 = 128;
const ORB_MARGIN: i32 = 18;
const ORB_CLASS: &str = "YOFU_ORB_LAYERED_V2";
const WM_ORB_PLACE: u32 = WM_USER + 40;
const WM_ORB_HIDE: u32 = WM_USER + 41;
const WM_ORB_PAINT: u32 = WM_USER + 42;
const WM_ORB_DESTROY: u32 = WM_USER + 43;

fn orb_class_wide() -> Vec<u16> {
    ORB_CLASS.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Singleton: найти уже живое окно Orb по имени класса.
fn find_orb_hwnd_by_class() -> Option<HWND> {
    let class = orb_class_wide();
    unsafe {
        let hwnd = FindWindowW(PCWSTR(class.as_ptr()), PCWSTR::null()).ok()?;
        if hwnd.0.is_null() || !IsWindow(hwnd).as_bool() {
            return None;
        }
        Some(hwnd)
    }
}

/// Закрыть чужие/лишние HWND того же класса (оставь `keep`, если задан).
fn close_duplicate_orb_windows(keep: Option<HWND>) {
    for _ in 0..8 {
        let Some(hwnd) = find_orb_hwnd_by_class() else {
            break;
        };
        if let Some(k) = keep {
            if hwnd.0 == k.0 {
                break;
            }
        }
        unsafe {
            let _ = PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
        }
        for _ in 0..40 {
            std::thread::sleep(std::time::Duration::from_millis(10));
            unsafe {
                if !IsWindow(hwnd).as_bool() {
                    break;
                }
            }
        }
    }
}

/// Подхватить уже существующий HWND в OrbHost (без CreateWindowEx).
fn adopt_existing_orb(hwnd: HWND) -> Result<(), String> {
    unsafe {
        if !IsWindow(hwnd).as_bool() {
            return Err("Orb HWND недействителен".into());
        }
        orb_apply_visibility(hwnd);
    }
    {
        let mut g = host().lock();
        g.hwnd = Some(hwnd);
        g.ready.store(true, Ordering::SeqCst);
    }
    // Лишние экземпляры того же класса — закрыть.
    close_duplicate_orb_windows(Some(hwnd));
    Ok(())
}

static ORB: OnceLock<Mutex<OrbHost>> = OnceLock::new();
static APP: OnceLock<Mutex<Option<AppHandle>>> = OnceLock::new();
static HOST_SPAWNING: AtomicBool = AtomicBool::new(false);
/// Панель открыта — ORB строго скрыт; WM_ORB_PLACE / ShowWindow не имеют права его показывать.
static IS_PANEL_OPEN: AtomicBool = AtomicBool::new(false);

struct DragState {
    active: bool,
    moved: bool,
    grab_x: i32,
    grab_y: i32,
    win_x: i32,
    win_y: i32,
}

struct OrbHost {
    hwnd: Option<HWND>,
    pid: u32,
    ready: AtomicBool,
    user_placed: AtomicBool,
    x: i32,
    y: i32,
    drag: DragState,
    hbmp: Option<HBITMAP>,
    hdc_mem: Option<HDC>,
}

unsafe impl Send for OrbHost {}

fn host() -> &'static Mutex<OrbHost> {
    ORB.get_or_init(|| {
        Mutex::new(OrbHost {
            hwnd: None,
            pid: 0,
            ready: AtomicBool::new(false),
            user_placed: AtomicBool::new(false),
            x: 80,
            y: 80,
            drag: DragState {
                active: false,
                moved: false,
                grab_x: 0,
                grab_y: 0,
                win_x: 0,
                win_y: 0,
            },
            hbmp: None,
            hdc_mem: None,
        })
    })
}

/// Единственная точка ShowWindow для ORB: при открытой панели — только SW_HIDE.
unsafe fn orb_apply_visibility(hwnd: HWND) {
    if IS_PANEL_OPEN.load(Ordering::SeqCst) {
        let _ = ShowWindow(hwnd, SW_HIDE);
    } else {
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    }
}

fn app_slot() -> &'static Mutex<Option<AppHandle>> {
    APP.get_or_init(|| Mutex::new(None))
}

pub fn set_app_handle(app: AppHandle) {
    *app_slot().lock() = Some(app);
}

pub fn orb_screen_pos() -> (i32, i32) {
    let g = host().lock();
    (g.x, g.y)
}

/// Мягко скрыть/показать Orb без сброса pid / follow (режим «Шар ↔️ Панель»).
/// `visible == false` ≡ панель открыта (`IS_PANEL_OPEN`); `true` ≡ панель свёрнута.
pub fn set_orb_visible(visible: bool) {
    IS_PANEL_OPEN.store(!visible, Ordering::SeqCst);
    let hwnd = host().lock().hwnd;
    let Some(hwnd) = hwnd else {
        return;
    };
    unsafe {
        orb_apply_visibility(hwnd);
        if visible {
            paint_layered(hwnd);
        }
    }
}

pub fn mark_panel_open() {
    set_orb_visible(false);
}

pub fn mark_panel_closed() {
    set_orb_visible(true);
}

unsafe fn ensure_bitmap(hwnd: HWND) {
    let mut g = host().lock();
    if g.hbmp.is_some() {
        return;
    }
    let hdc_screen = GetDC(hwnd);
    let hdc_mem = CreateCompatibleDC(hdc_screen);
    let mut bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: ORB_PX as i32,
            biHeight: -(ORB_PX as i32), // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0 as u32,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
    let hbmp = CreateDIBSection(hdc_mem, &bmi, DIB_RGB_COLORS, &mut bits, None, 0).ok();
    let _ = ReleaseDC(hwnd, hdc_screen);
    let Some(hbmp) = hbmp else {
        let _ = DeleteDC(hdc_mem);
        return;
    };
    let pixels = render_orb_bgra(ORB_PX);
    if !bits.is_null() {
        std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits as *mut u8, pixels.len());
    }
    let _ = SelectObject(hdc_mem, hbmp);
    g.hbmp = Some(hbmp);
    g.hdc_mem = Some(hdc_mem);
}

unsafe fn paint_layered(hwnd: HWND) {
    ensure_bitmap(hwnd);
    let g = host().lock();
    let Some(hdc_mem) = g.hdc_mem else {
        return;
    };
    let x = g.x;
    let y = g.y;
    drop(g);

    let size = windows::Win32::Foundation::SIZE {
        cx: ORB_SIZE,
        cy: ORB_SIZE,
    };
    let src = POINT { x: 0, y: 0 };
    let dst = POINT { x, y };
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: 255,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };
    let hdc_screen = GetDC(HWND::default());
    let _ = UpdateLayeredWindow(
        hwnd,
        hdc_screen,
        Some(&dst),
        Some(&size),
        hdc_mem,
        Some(&src),
        windows::Win32::Foundation::COLORREF(0),
        Some(&blend),
        ULW_ALPHA,
    );
    let _ = ReleaseDC(HWND::default(), hdc_screen);
}

fn open_panel_from_orb() {
    // Строго: шар скрыт → панель открыта (оба сразу не показываем).
    IS_PANEL_OPEN.store(true, Ordering::SeqCst);
    if let Some(hwnd) = host().lock().hwnd {
        unsafe {
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
    }
    if let Some(app) = app_slot().lock().clone() {
        let _ = crate::window_ctl::show_panel_near_orb_inner(&app);
    }
}

unsafe extern "system" fn orb_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        m if m == WM_ORB_PAINT => {
            paint_layered(hwnd);
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let mut wr = RECT::default();
            let _ = GetWindowRect(hwnd, &mut wr);
            {
                let mut g = host().lock();
                g.drag.active = true;
                g.drag.moved = false;
                g.drag.grab_x = pt.x;
                g.drag.grab_y = pt.y;
                g.drag.win_x = wr.left;
                g.drag.win_y = wr.top;
            }
            let _ = SetCapture(hwnd);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let dragging = host().lock().drag.active;
            if dragging {
                let mut pt = POINT::default();
                let _ = GetCursorPos(&mut pt);
                let (nx, ny, moved) = {
                    let mut g = host().lock();
                    let dx = pt.x - g.drag.grab_x;
                    let dy = pt.y - g.drag.grab_y;
                    if !g.drag.moved && (dx.abs() > 3 || dy.abs() > 3) {
                        g.drag.moved = true;
                    }
                    let nx = g.drag.win_x + dx;
                    let ny = g.drag.win_y + dy;
                    if g.drag.moved {
                        g.x = nx;
                        g.y = ny;
                    }
                    (nx, ny, g.drag.moved)
                };
                if moved {
                    let show_flag = if IS_PANEL_OPEN.load(Ordering::SeqCst) {
                        SWP_NOSIZE | SWP_NOACTIVATE
                    } else {
                        SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW
                    };
                    let _ = SetWindowPos(hwnd, HWND_TOPMOST, nx, ny, 0, 0, show_flag);
                    if !IS_PANEL_OPEN.load(Ordering::SeqCst) {
                        paint_layered(hwnd);
                    }
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let _ = ReleaseCapture();
            let moved = {
                let mut g = host().lock();
                g.drag.active = false;
                let moved = g.drag.moved;
                if moved {
                    g.user_placed.store(true, Ordering::SeqCst);
                }
                moved
            };
            if !moved {
                open_panel_from_orb();
            }
            LRESULT(0)
        }
        m if m == WM_ORB_PLACE => {
            let pid = wparam.0 as u32;
            let panel_open = IS_PANEL_OPEN.load(Ordering::SeqCst);
            let user_placed = host().lock().user_placed.load(Ordering::SeqCst);
            // Пользователь уже перетащил Orb — только обновить PID, позицию не трогаем.
            if user_placed {
                host().lock().pid = pid;
                unsafe {
                    orb_apply_visibility(hwnd);
                    if !panel_open {
                        paint_layered(hwnd);
                    }
                }
                return LRESULT(0);
            }
            let (x, y) = match find_process_hwnd(pid) {
                Ok(game) => {
                    let mut rc = RECT::default();
                    if GetWindowRect(game, &mut rc).is_ok() {
                        (
                            (rc.right - ORB_SIZE - ORB_MARGIN).max(rc.left + 4),
                            (rc.bottom - ORB_SIZE - ORB_MARGIN).max(rc.top + 4),
                        )
                    } else {
                        (48, 48)
                    }
                }
                Err(_) => (48, 48),
            };
            let same = {
                let mut g = host().lock();
                let same = g.x == x && g.y == y && g.pid == pid;
                g.x = x;
                g.y = y;
                g.pid = pid;
                same
            };
            // Не дёргаем SetWindowPos, если координаты не изменились.
            // При открытой панели — без SWP_SHOWWINDOW (иначе HWND снова станет видимым).
            if !same {
                let flags = if panel_open {
                    SWP_NOACTIVATE
                } else {
                    SWP_NOACTIVATE | SWP_SHOWWINDOW
                };
                let _ = SetWindowPos(hwnd, HWND_TOPMOST, x, y, ORB_SIZE, ORB_SIZE, flags);
            }
            unsafe {
                orb_apply_visibility(hwnd);
                if !panel_open {
                    paint_layered(hwnd);
                }
            }
            LRESULT(0)
        }
        m if m == WM_ORB_HIDE => {
            let _ = ShowWindow(hwnd, SW_HIDE);
            IS_PANEL_OPEN.store(false, Ordering::SeqCst);
            let mut g = host().lock();
            g.pid = 0;
            g.user_placed.store(false, Ordering::SeqCst);
            LRESULT(0)
        }
        m if m == WM_ORB_DESTROY => {
            let _ = DestroyWindow(hwnd);
            PostQuitMessage(0);
            LRESULT(0)
        }
        WM_DESTROY => {
            let mut g = host().lock();
            if let Some(h) = g.hbmp.take() {
                let _ = DeleteObject(h);
            }
            if let Some(dc) = g.hdc_mem.take() {
                let _ = DeleteDC(dc);
            }
            g.hwnd = None;
            g.ready.store(false, Ordering::SeqCst);
            g.pid = 0;
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn ensure_host() -> Result<(), String> {
    // 1) Наш сохранённый HWND жив — только показать (если панель не открыта).
    {
        let g = host().lock();
        if let Some(hwnd) = g.hwnd {
            unsafe {
                if IsWindow(hwnd).as_bool() {
                    orb_apply_visibility(hwnd);
                    g.ready.store(true, Ordering::SeqCst);
                    drop(g);
                    close_duplicate_orb_windows(Some(hwnd));
                    return Ok(());
                }
            }
        }
    }
    // 2) FindWindowW: в системе уже есть окно класса Orb — переиспользуем, не CreateWindowEx.
    if let Some(existing) = find_orb_hwnd_by_class() {
        adopt_existing_orb(existing)?;
        return Ok(());
    }
    // Протухший указатель — сбрасываем перед новым CreateWindowEx.
    {
        let mut g = host().lock();
        if g.hwnd.is_some() {
            g.hwnd = None;
            g.ready.store(false, Ordering::SeqCst);
        }
    }
    if HOST_SPAWNING.swap(true, Ordering::SeqCst) {
        for _ in 0..100 {
            std::thread::sleep(std::time::Duration::from_millis(10));
            let g = host().lock();
            if let Some(hwnd) = g.hwnd {
                unsafe {
                    if IsWindow(hwnd).as_bool() {
                        orb_apply_visibility(hwnd);
                        return Ok(());
                    }
                }
            }
            if let Some(existing) = find_orb_hwnd_by_class() {
                drop(g);
                adopt_existing_orb(existing)?;
                return Ok(());
            }
        }
        return Err("Orb host уже создаётся".into());
    }
    let (tx, rx) = std::sync::mpsc::channel::<Result<(), String>>();
    let spawn = std::thread::Builder::new()
        .name("yofu-orb".into())
        .spawn(move || unsafe {
            // Ещё раз: живой HWND / FindWindow — без второго CreateWindowEx.
            if let Some(hwnd) = host().lock().hwnd {
                if IsWindow(hwnd).as_bool() {
                    HOST_SPAWNING.store(false, Ordering::SeqCst);
                    orb_apply_visibility(hwnd);
                    host().lock().ready.store(true, Ordering::SeqCst);
                    let _ = tx.send(Ok(()));
                    return;
                }
            }
            if let Some(existing) = find_orb_hwnd_by_class() {
                HOST_SPAWNING.store(false, Ordering::SeqCst);
                let _ = adopt_existing_orb(existing);
                let _ = tx.send(Ok(()));
                return;
            }
            // На всякий случай снести сирот того же класса перед созданием.
            close_duplicate_orb_windows(None);

            let class = orb_class_wide();
            let hmod = match GetModuleHandleW(None) {
                Ok(h) => h,
                Err(e) => {
                    HOST_SPAWNING.store(false, Ordering::SeqCst);
                    let _ = tx.send(Err(e.to_string()));
                    return;
                }
            };
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(orb_wnd_proc),
                hInstance: hmod.into(),
                hCursor: LoadCursorW(None, IDC_HAND).unwrap_or(HCURSOR::default()),
                lpszClassName: PCWSTR(class.as_ptr()),
                ..Default::default()
            };
            let _ = RegisterClassExW(&wc);
            let title: Vec<u16> = "YOFU Orb\0".encode_utf16().collect();
            let hwnd = match CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                PCWSTR(class.as_ptr()),
                PCWSTR(title.as_ptr()),
                WS_POPUP,
                80,
                80,
                ORB_SIZE,
                ORB_SIZE,
                None,
                None,
                hmod,
                None,
            ) {
                Ok(h) => h,
                Err(e) => {
                    HOST_SPAWNING.store(false, Ordering::SeqCst);
                    let _ = tx.send(Err(format!("CreateWindowEx Orb: {e}")));
                    return;
                }
            };
            {
                let mut g = host().lock();
                g.hwnd = Some(hwnd);
                g.ready.store(true, Ordering::SeqCst);
            }
            HOST_SPAWNING.store(false, Ordering::SeqCst);
            paint_layered(hwnd);
            orb_apply_visibility(hwnd);
            close_duplicate_orb_windows(Some(hwnd));
            let _ = tx.send(Ok(()));

            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).into() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            {
                let mut g = host().lock();
                g.hwnd = None;
                g.ready.store(false, Ordering::SeqCst);
            }
        });
    if let Err(e) = spawn {
        HOST_SPAWNING.store(false, Ordering::SeqCst);
        return Err(e.to_string());
    }

    rx.recv()
        .map_err(|_| "Orb thread не ответил".to_string())?
}

fn post_to_orb(msg: u32, wparam: usize) -> Result<(), String> {
    let hwnd = host()
        .lock()
        .hwnd
        .ok_or_else(|| "Orb HWND не создан".to_string())?;
    unsafe {
        PostMessageW(hwnd, msg, WPARAM(wparam), LPARAM(0)).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn cleanup_after_process_exit(pid: u32) {
    // Плановый рестарт ConnectAsync — ничего не делаем
    if crate::memory::session::is_planned_restart() {
        return;
    }

    // Игра закрыта пользователем: UI → «Ожидание подключения», файлы/bak НЕ трогаем
    host().lock().pid = 0;
    host().lock().user_placed.store(false, Ordering::SeqCst);
    let _ = post_to_orb(WM_ORB_HIDE, 0);
    let _ = post_to_orb(WM_ORB_DESTROY, 0);

    if let Some(app) = app_slot().lock().clone() {
        if let Some(mem) = app.try_state::<crate::memory::AppMemory>() {
            let _ = mem.detach_if_pid(pid);
        }
        if let Some(panel) = app.get_webview_window("panel") {
            let _ = panel.hide();
        }
        if let Some(main) = app.get_webview_window("main") {
            let _ = main.show();
        }
        // без CleanupSession / без удаления temp и .bak
        let _ = app.emit("yofu://awaiting-connect", pid);
    }
}

/// Текущий PID, за которым следует Orb (0 = нет).
pub fn current_follow_pid() -> u32 {
    host().lock().pid
}

/// Отписаться от вотчера старого процесса без cleanup (перед kill в ConnectAsync).
pub fn detach_follow_without_cleanup() {
    host().lock().pid = 0;
}

pub fn try_app_handle() -> Option<AppHandle> {
    app_slot().lock().clone()
}

/// Сбросить user_placed и привязать ORB к RECT нового окна (без старта follow-потока).
/// Не трогает IS_PANEL_OPEN — если панель открыта, PLACE только обновит координаты.
pub fn force_place_on_pid(pid: u32) {
    if pid == 0 || host().lock().hwnd.is_none() {
        return;
    }
    host().lock().user_placed.store(false, Ordering::SeqCst);
    let _ = post_to_orb(WM_ORB_PLACE, pid as usize);
}

#[tauri::command]
pub fn show_native_orb(pid: u32) -> Result<(), String> {
    let _ = find_process_hwnd(pid);
    ensure_host()?;
    for _ in 0..80 {
        if host().lock().ready.load(Ordering::SeqCst) && host().lock().hwnd.is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    if host().lock().hwnd.is_none() {
        return Err("Не удалось создать окно Orb".into());
    }
    host().lock().user_placed.store(false, Ordering::SeqCst);
    // Не сбрасываем IS_PANEL_OPEN здесь — иначе таймер PLACE снова покажет шар рядом с панелью.
    post_to_orb(WM_ORB_PLACE, pid as usize)?;

    let follow = pid;
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(std::time::Duration::from_millis(800));
            let g = host().lock();
            if g.pid != follow {
                break;
            }
            let placed = g.user_placed.load(Ordering::SeqCst);
            let ready = g.ready.load(Ordering::SeqCst);
            drop(g);

            if !process_alive(follow) {
                if crate::memory::session::is_planned_restart() {
                    // Игру убивает ConnectAsync — не трогаем сессию/оверлей
                    break;
                }
                cleanup_after_process_exit(follow);
                break;
            }
            if !ready {
                break;
            }
            if !placed {
                let _ = post_to_orb(WM_ORB_PLACE, follow as usize);
            }
        }
    });
    Ok(())
}

#[tauri::command]
pub fn hide_native_orb() -> Result<(), String> {
    host().lock().pid = 0;
    host().lock().user_placed.store(false, Ordering::SeqCst);
    IS_PANEL_OPEN.store(false, Ordering::SeqCst);
    if host().lock().hwnd.is_some() {
        let _ = post_to_orb(WM_ORB_HIDE, 0);
    }
    Ok(())
}
