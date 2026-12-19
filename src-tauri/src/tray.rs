//! Tray: an icon that draws the three pedals, lit like the cards in the app, and "Start with Windows".

use std::{sync::Mutex, thread, time::Duration};
use tauri::{image::Image, AppHandle};
use windows::{
    core::{w, PCWSTR},
    Win32::System::Registry::{
        RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ,
    },
};

pub const ID: &str = "main";
const SIZE: u32 = 32;

/// Lit pedals, and a counter per pedal so a finished flash can't switch off a newer press.
static LIT: Mutex<([bool; 3], [u32; 3])> = Mutex::new(([false; 3], [0; 3]));

/// `state`: "on", "off" or "flash" (lit briefly), as sent to the app window.
pub fn light(app: &AppHandle, pedal: usize, state: &str) {
    let mut g = LIT.lock().unwrap();
    g.0[pedal] = state != "off";
    g.1[pedal] += 1;
    redraw(app, g.0);
    if state == "flash" {
        let (app, gen) = (app.clone(), g.1[pedal]);
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(180));
            let mut g = LIT.lock().unwrap();
            if g.1[pedal] == gen {
                g.0[pedal] = false;
                redraw(&app, g.0);
            }
        });
    }
}

fn redraw(app: &AppHandle, lit: [bool; 3]) {
    if let Some(tray) = app.tray_by_id(ID) {
        let _ = tray.set_icon(Some(icon(lit)));
    }
}

/// Three upright pedals with a dark outline (readable on light and dark taskbars); lit ones in cyan.
pub fn icon(lit: [bool; 3]) -> Image<'static> {
    let mut px = vec![0u8; (SIZE * SIZE * 4) as usize];
    for (p, on) in lit.into_iter().enumerate() {
        let (x0, y0, w, h) = (1 + p as i32 * 11, 3, 8, 26);
        let fill: [u8; 3] = if on { [34, 211, 238] } else { [96, 104, 124] };
        for y in y0..y0 + h {
            for x in x0..x0 + w {
                // rounded corners, radius 3
                let (dx, dy) = ((x - x0).min(x0 + w - 1 - x), (y - y0).min(y0 + h - 1 - y));
                if dx < 2 && dy < 2 && dx + dy < 2 {
                    continue;
                }
                let edge = dx == 0 || dy == 0 || (dx + dy == 2 && dx < 2 && dy < 2);
                let rgb = if edge { [16, 20, 32] } else { fill };
                let i = ((y as u32 * SIZE + x as u32) * 4) as usize;
                px[i..i + 4].copy_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
            }
        }
    }
    Image::new_owned(px, SIZE, SIZE)
}

const RUN_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const RUN_NAME: PCWSTR = w!("Pedal");

pub fn autostart() -> bool {
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN_KEY,
            RUN_NAME,
            RRF_RT_REG_SZ,
            None,
            None,
            None,
        )
        .is_ok()
    }
}

/// Adds or removes this exe (started hidden in the tray) under the user's Run key.
pub fn set_autostart(on: bool) {
    unsafe {
        if on {
            let Ok(exe) = std::env::current_exe() else {
                return;
            };
            let cmd: Vec<u16> = format!("\"{}\" --hidden", exe.display())
                .encode_utf16()
                .chain([0])
                .collect();
            let _ = RegSetKeyValueW(
                HKEY_CURRENT_USER,
                RUN_KEY,
                RUN_NAME,
                REG_SZ.0,
                Some(cmd.as_ptr() as _),
                (cmd.len() * 2) as u32,
            );
        } else {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, RUN_NAME);
        }
    }
}
