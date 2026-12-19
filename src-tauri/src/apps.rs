//! Open apps (one entry per exe) with their window title and icon, for the app picker.

use crate::win::{exe_name, exe_path_of};
use base64::{engine::general_purpose::STANDARD, Engine};
use windows::{
    core::{BOOL, PCWSTR},
    Win32::{
        Foundation::{HWND, LPARAM},
        Graphics::{
            Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED},
            Gdi::{
                CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, GetObjectW, BITMAP,
                BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
            },
        },
        UI::{
            Shell::ExtractIconExW,
            WindowsAndMessaging::{
                DestroyIcon, EnumWindows, GetIconInfo, GetWindowLongW, GetWindowTextW,
                IsWindowVisible, GWL_EXSTYLE, HICON, ICONINFO, WS_EX_TOOLWINDOW,
            },
        },
    },
};

#[derive(serde::Serialize)]
pub struct AppInfo {
    exe: String,
    title: String,
    /// PNG data URL, if the exe has an icon.
    icon: Option<String>,
}

pub fn open_apps() -> Vec<AppInfo> {
    unsafe extern "system" fn cb(hwnd: HWND, l: LPARAM) -> BOOL {
        let out = &mut *(l.0 as *mut Vec<(String, String)>);
        if is_app_window(hwnd) {
            let mut buf = [0u16; 256];
            let n = GetWindowTextW(hwnd, &mut buf);
            if let (true, Some(path)) = (n > 0, exe_path_of(hwnd)) {
                out.push((path, String::from_utf16_lossy(&buf[..n as usize])));
            }
        }
        BOOL(1)
    }
    let mut found: Vec<(String, String)> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(cb), LPARAM(&mut found as *mut _ as isize));
    }
    let own = std::env::current_exe()
        .ok()
        .map(|p| p.to_string_lossy().to_lowercase());
    let mut apps: Vec<AppInfo> = Vec::new();
    for (path, title) in found {
        let exe = exe_name(&path);
        if apps.iter().any(|a| a.exe == exe) || own.as_deref() == Some(&path.to_lowercase()) {
            continue;
        }
        apps.push(AppInfo {
            icon: icon_data_url(&path),
            exe,
            title,
        });
    }
    apps.sort_by_key(|a| a.title.to_lowercase());
    apps
}

/// Visible, not cloaked (hidden UWP frames), not a tool window.
unsafe fn is_app_window(hwnd: HWND) -> bool {
    let mut cloaked = 0u32;
    let _ = DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, &mut cloaked as *mut _ as _, 4);
    IsWindowVisible(hwnd).as_bool()
        && cloaked == 0
        && GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 == 0
}

pub fn icon_data_url(exe_path: &str) -> Option<String> {
    let png = unsafe { icon_png(exe_path)? };
    Some(format!("data:image/png;base64,{}", STANDARD.encode(png)))
}

unsafe fn icon_png(exe_path: &str) -> Option<Vec<u8>> {
    let wide: Vec<u16> = exe_path.encode_utf16().chain([0]).collect();
    let mut icon = HICON::default();
    if ExtractIconExW(PCWSTR(wide.as_ptr()), 0, Some(&mut icon), None, 1) == 0 || icon.is_invalid()
    {
        return None;
    }
    let mut info = ICONINFO::default();
    let result = GetIconInfo(icon, &mut info).ok().and_then(|_| {
        let mut bm = BITMAP::default();
        GetObjectW(
            info.hbmColor.into(),
            size_of::<BITMAP>() as i32,
            Some(&mut bm as *mut _ as _),
        );
        let (w, h) = (bm.bmWidth, bm.bmHeight);
        if w <= 0 || h <= 0 {
            return None;
        }
        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h, // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut px = vec![0u8; (w * h * 4) as usize];
        let dc = CreateCompatibleDC(None);
        let lines = GetDIBits(
            dc,
            info.hbmColor,
            0,
            h as u32,
            Some(px.as_mut_ptr() as _),
            &mut bmi,
            DIB_RGB_COLORS,
        );
        let _ = DeleteDC(dc);
        if lines == 0 {
            return None;
        }
        let has_alpha = px.chunks(4).any(|p| p[3] != 0);
        for p in px.chunks_mut(4) {
            p.swap(0, 2); // BGRA -> RGBA
            if !has_alpha {
                p[3] = 255; // old icons without alpha channel
            }
        }
        let mut out = Vec::new();
        let mut enc = png::Encoder::new(&mut out, w as u32, h as u32);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().ok()?.write_image_data(&px).ok()?;
        Some(out)
    });
    let _ = DeleteObject(info.hbmColor.into());
    let _ = DeleteObject(info.hbmMask.into());
    let _ = DestroyIcon(icon);
    result
}
