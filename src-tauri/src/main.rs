#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod apps;
mod config;
mod pedal;
mod tray;
mod win;

use config::{Action, Config, Press, Step};
use pedal::{Pedal, Status};
use std::{
    path::PathBuf,
    sync::{mpsc, Arc, Mutex, RwLock},
    thread,
    time::Duration,
};
use tauri::{
    menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, State, WindowEvent,
};

struct AppState {
    config: Arc<RwLock<Config>>,
    path: PathBuf,
}

#[tauri::command]
fn get_config(state: State<AppState>) -> Config {
    state.config.read().unwrap().clone()
}

#[tauri::command]
fn save_config(state: State<AppState>, config: Config) -> Result<(), String> {
    config.save(&state.path)?;
    *state.config.write().unwrap() = config;
    Ok(())
}

#[tauri::command]
async fn pedal_status() -> Result<Status, String> {
    let status = Pedal::open()?.status()?;
    win::set_triggers(status.vks);
    Ok(status)
}

#[tauri::command]
fn start_recording() {
    win::start_recording();
}

#[tauri::command]
async fn pick_file() -> Option<String> {
    win::pick_file()
}

#[tauri::command]
fn recorded_steps() -> Vec<Step> {
    win::recorded_steps()
}

#[tauri::command]
fn stop_recording() -> Vec<Step> {
    win::stop_recording()
}

#[tauri::command]
async fn list_apps() -> Vec<apps::AppInfo> {
    apps::open_apps()
}

/// LCtrl, LShift, LAlt, LWin for modifier bits 1, 2, 4, 8.
fn mod_vks(mods: u8) -> Vec<u16> {
    [(1, 0xA2), (2, 0xA0), (4, 0xA4), (8, 0x5B)]
        .into_iter()
        .filter(|(bit, _)| mods & bit != 0)
        .map(|(_, vk)| vk)
        .collect()
}

fn play(steps: Vec<Step>) {
    let pause = || thread::sleep(Duration::from_millis(15)); // some apps and games miss zero-length taps
    for s in steps {
        thread::sleep(Duration::from_millis(s.delay as u64));
        s.hold.iter().for_each(|&vk| win::send_key(vk, true));
        for &vk in &s.taps {
            win::send_key(vk, true);
            pause();
            win::send_key(vk, false);
            pause();
        }
        if s.taps.is_empty() {
            pause();
        }
        s.hold.iter().rev().for_each(|&vk| win::send_key(vk, false));
    }
}

/// `vk` 0 = modifiers only.
fn send_combo(vk: u16, mods: u8, down: bool) {
    if down {
        mod_vks(mods)
            .into_iter()
            .for_each(|m| win::send_key(m, true));
        if vk != 0 {
            win::send_key(vk, true);
        }
    } else {
        if vk != 0 {
            win::send_key(vk, false);
        }
        mod_vks(mods)
            .into_iter()
            .rev()
            .for_each(|m| win::send_key(m, false));
    }
}

/// A held key combo and the flag that stops its auto-repeat (locked while sending).
type Held = (u16, u8, Arc<Mutex<bool>>);

/// Turns pedal presses into actions for whatever app is in the foreground.
fn run_engine(config: Arc<RwLock<Config>>, rx: mpsc::Receiver<(usize, bool)>, app: AppHandle) {
    let mut pressed = [false; 3];
    // Released when the pedal comes up; the flag stops auto-repeat (locked while sending).
    let mut holding: [Option<Held>; 3] = Default::default();
    let mut toggled: [Option<(u16, u8)>; 3] = Default::default(); // released by the next press
    for (pedal, down) in rx {
        if down {
            if pressed[pedal] {
                continue; // auto-repeat while held
            }
            pressed[pedal] = true;
            let exe = win::foreground_exe();
            // What the card shows: "on" while a key is held down, "off", or a short "flash".
            let mut state = "flash";
            if let Some((vk, mods)) = toggled[pedal].take() {
                send_combo(vk, mods, false); // second press of a toggle, whatever app is in front
                state = "off";
            } else {
                let cfg = config.read().unwrap();
                match cfg.resolve(&exe, pedal) {
                    Some(Action::Key {
                        vk,
                        mods,
                        press,
                        repeat,
                    }) => {
                        send_combo(vk, mods, true);
                        match press {
                            Press::Hold => {
                                let stop = Arc::new(Mutex::new(false));
                                if repeat && vk != 0 {
                                    let stop = stop.clone();
                                    thread::spawn(move || {
                                        let (delay, interval) = win::repeat_timing();
                                        thread::sleep(Duration::from_millis(delay));
                                        loop {
                                            {
                                                let stopped = stop.lock().unwrap();
                                                if *stopped {
                                                    break; // locked: the release can't slip in between
                                                }
                                                win::send_key(vk, true);
                                            }
                                            thread::sleep(Duration::from_millis(interval));
                                        }
                                    });
                                }
                                holding[pedal] = Some((vk, mods, stop));
                                state = "on";
                            }
                            Press::Toggle => {
                                toggled[pedal] = Some((vk, mods));
                                state = "on";
                            }
                            Press::Tap => {
                                thread::sleep(Duration::from_millis(15));
                                send_combo(vk, mods, false);
                            }
                        }
                    }
                    Some(Action::Run { path, args }) => win::run(&path, &args),
                    Some(Action::Macro { id }) => {
                        if let Some(steps) = cfg.macro_steps(&id) {
                            thread::spawn(move || play(steps));
                        }
                    }
                    _ => {}
                }
            }
            light(&app, pedal, state, exe);
        } else {
            pressed[pedal] = false;
            if let Some((vk, mods, stop)) = holding[pedal].take() {
                let mut stopped = stop.lock().unwrap();
                *stopped = true;
                send_combo(vk, mods, false);
                drop(stopped);
                light(&app, pedal, "off", String::new());
            }
        }
    }
}

/// Shows a pedal's state in the app window and the tray icon.
fn light(app: &AppHandle, pedal: usize, state: &str, exe: String) {
    tray::light(app, pedal, state);
    let _ = app.emit("pedal", (pedal, state, exe));
}

fn show(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            get_config,
            save_config,
            pedal_status,
            start_recording,
            recorded_steps,
            stop_recording,
            list_apps,
            pick_file
        ])
        .setup(|app| {
            let path = app.path().app_config_dir()?.join("config.json");
            let config = Arc::new(RwLock::new(Config::load(&path)));
            app.manage(AppState {
                config: config.clone(),
                path,
            });

            let (tx, rx) = mpsc::channel();
            win::start_hook(tx);
            let handle = app.handle().clone();
            thread::spawn(move || run_engine(config, rx, handle));

            let autostart = CheckMenuItem::with_id(
                app,
                "autostart",
                "Start with Windows",
                true,
                tray::autostart(),
                None::<&str>,
            )?;
            let menu = Menu::with_items(
                app,
                &[
                    &MenuItem::with_id(app, "show", "Open", true, None::<&str>)?,
                    &PredefinedMenuItem::separator(app)?,
                    &autostart,
                    &PredefinedMenuItem::separator(app)?,
                    &MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?,
                ],
            )?;
            TrayIconBuilder::with_id(tray::ID)
                .icon(tray::icon([false; 3]))
                .tooltip("Pedal")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(move |app, e| match e.id.as_ref() {
                    "show" => show(app),
                    "autostart" => {
                        let on = !tray::autostart();
                        tray::set_autostart(on);
                        let _ = autostart.set_checked(tray::autostart());
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, e| {
                    if let TrayIconEvent::DoubleClick {
                        button: MouseButton::Left,
                        ..
                    } = e
                    {
                        show(tray.app_handle());
                    }
                })
                .build(app)?;

            if std::env::args().any(|a| a == "--hidden") {
                if let Some(w) = app.get_webview_window("main") {
                    w.hide()?;
                }
            }
            Ok(())
        })
        .on_window_event(|w, e| {
            if let WindowEvent::CloseRequested { api, .. } = e {
                api.prevent_close();
                let _ = w.hide();
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running app");
}
