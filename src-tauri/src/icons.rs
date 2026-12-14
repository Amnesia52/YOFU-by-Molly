use base64::{engine::general_purpose::STANDARD as B64, Engine};
use image::{ImageBuffer, Rgba, RgbaImage};
use std::io::Cursor;
use windows::core::PCWSTR;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits,
    ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HGDIOBJ,
};
use windows::Win32::UI::Shell::{SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON};
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, DrawIconEx, DI_NORMAL};

/// PNG (base64) иконка файла/exe — для списка процессов.
#[tauri::command]
pub fn get_file_icon(path: String) -> Result<Option<String>, String> {
    if path.is_empty() {
        return Ok(None);
    }
    let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    let mut info = SHFILEINFOW::default();
    let ok = unsafe {
        SHGetFileInfoW(
            PCWSTR(wide.as_ptr()),
            Default::default(),
            Some(&mut info),
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        )
    };
    if ok == 0 || info.hIcon.is_invalid() {
        return Ok(None);
    }

    let size = 32i32;
    let result = unsafe { hicon_to_png_base64(info.hIcon, size) };
    unsafe {
        let _ = DestroyIcon(info.hIcon);
    }
    result.map(Some)
}

unsafe fn hicon_to_png_base64(icon: windows::Win32::UI::WindowsAndMessaging::HICON, size: i32) -> Result<String, String> {
    let hdc = GetDC(HWND::default());
    if hdc.is_invalid() {
        return Err("GetDC failed".into());
    }
    let mem = CreateCompatibleDC(hdc);
    let bmp = CreateCompatibleBitmap(hdc, size, size);
    let old = SelectObject(mem, HGDIOBJ(bmp.0));

    let _ = DrawIconEx(mem, 0, 0, icon, size, size, 0, None, DI_NORMAL);

    let mut bi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size,
            biHeight: -size, // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0 as u32,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut pixels = vec![0u8; (size * size * 4) as usize];
    let got = GetDIBits(
        mem,
        bmp,
        0,
        size as u32,
        Some(pixels.as_mut_ptr() as *mut _),
        &mut bi,
        DIB_RGB_COLORS,
    );

    SelectObject(mem, old);
    let _ = DeleteObject(HGDIOBJ(bmp.0));
    let _ = DeleteDC(mem);
    ReleaseDC(HWND::default(), hdc);

    if got == 0 {
        return Err("GetDIBits failed".into());
    }

    // BGRA -> RGBA
    let mut img: RgbaImage = ImageBuffer::new(size as u32, size as u32);
    for y in 0..size as u32 {
        for x in 0..size as u32 {
            let i = ((y * size as u32 + x) * 4) as usize;
            let b = pixels[i];
            let g = pixels[i + 1];
            let r = pixels[i + 2];
            let a = pixels[i + 3];
            img.put_pixel(x, y, Rgba([r, g, b, a]));
        }
    }

    let mut png = Cursor::new(Vec::new());
    img.write_to(&mut png, image::ImageFormat::Png)
        .map_err(|e| format!("png: {e}"))?;
    Ok(format!("data:image/png;base64,{}", B64.encode(png.into_inner())))
}
