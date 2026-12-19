<div align="center">

# PEDAL//CTRL

**Keys, macros and launchers for USB foot pedals, per app, no vendor software.**

[![CI](https://img.shields.io/github/actions/workflow/status/Nachtalb/pedal-ctrl/ci.yml?branch=main&label=CI&logo=githubactions&logoColor=white)](https://github.com/Nachtalb/pedal-ctrl/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/Nachtalb/pedal-ctrl?logo=github)](https://github.com/Nachtalb/pedal-ctrl/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/Nachtalb/pedal-ctrl/total?logo=github)](https://github.com/Nachtalb/pedal-ctrl/releases)
[![License: MIT](https://img.shields.io/github/license/Nachtalb/pedal-ctrl)](LICENSE)
<br>
[![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4?logo=windows&logoColor=white)](#install)
[![Tauri](https://img.shields.io/badge/Tauri-2-24C8D8?logo=tauri&logoColor=white)](https://tauri.app)
[![Rust](https://img.shields.io/badge/Rust-stable-000000?logo=rust&logoColor=white)](https://www.rust-lang.org)

<img src="docs/screenshots/pedals.jpg" alt="PEDAL//CTRL pedal setup" width="780">

</div>

## Features

- **Any key, including F13–F24**: Ctrl, Shift, Alt and Win on their own or with a key.
- **Tap, Hold or Toggle** per pedal. Hold can auto-repeat at your Windows keyboard repeat rate.
- **Recordable macros**: type them once. Held keys and taps are told apart, and steps and delays stay editable.
- **Run anything**: programs, scripts, shortcuts, folders or URLs, with optional arguments.
- **Per-app actions**: pick an app and give a pedal a different action there, or block it. The mode follows from what you set up; there is no mode switch.
  - Only an *Everywhere* action → global
  - Plus app rows → global, with app overrides
  - App rows only → those apps only
- **Live feedback**: the cards light up as you press, and the tray icon shows all three pedals.
- **Lives in the tray**: closing the window keeps it running. The tray menu has *Start with Windows*.
- **Talks to the pedal directly**: reads its firmware and key slots, and reprograms it only when needed. See [the protocol notes](docs/protocol.md).

<div align="center">
<img src="docs/screenshots/macros.jpg" alt="Macro editor" width="780">
</div>

## Install

Download `PedalCtrl-x.y.z-setup.exe` from the [latest release](https://github.com/Nachtalb/pedal-ctrl/releases/latest) and run it. It installs for the current user, so no admin rights are needed. A portable `.exe` is attached too.

Windows SmartScreen may warn about an unsigned app. Choose *More info → Run anyway*.

### Supported hardware

Built and tested with the [PCsensor USB three-pedal switch](https://pcsensor.com/product/pcsensor-usb-custom-three-pedal-switch-universal-usb-foot-pedal-b-ultrasound-gastroscope-color-ultrasound-switch-programmable-button-pacs-his/), firmware **FS2020U1** (USB `1A86:E026`, "FootSwitch"). It is also sold under other names, such as iKKEGOL; [search for FS2020U1](https://de.aliexpress.com/w/wholesale-FS2020U1.html) to find it. The same protocol is used across PCsensor's range (`1A86:E02x`, `0C45:7403…`, `413D:…`, `3553:…`). Other models may work but are untested; reports are welcome.

## How it works

The pedal is a USB keyboard. PEDAL//CTRL makes each pedal send a key that no real keyboard has (F22, F23 and F24 unless it already sends distinct F13–F24 keys). A low-level keyboard hook then catches those keys and does whatever you set up for the app in the foreground.

- This is not a driver; the app has to be running, which is why it lives in the tray.
- Settings are stored in `%APPDATA%\local.pedal-app\config.json`.
- The pedal's onboard memory only holds the trigger keys, so if you unplug it and use it elsewhere it still sends F22–F24.

## Build from source

Requirements: [Rust](https://rustup.rs), [Node.js](https://nodejs.org) 20+ and the [Tauri prerequisites](https://tauri.app/start/prerequisites/) for Windows.

```powershell
npm ci
npx tauri dev     # run with hot reload
npx tauri build   # installer in src-tauri\target\release\bundle\nsis
```

### Project layout

| Path | What |
|---|---|
| `src/` | Frontend: plain HTML, CSS and JS, no bundler |
| `src-tauri/src/pedal.rs` | Reads and programs the pedal over HID |
| `src-tauri/src/win.rs` | Keyboard hook, key sending, macro recording, launching |
| `src-tauri/src/main.rs` | Action engine, Tauri commands, tray |
| `src-tauri/src/tray.rs` | Live tray icon and *Start with Windows* |
| `tools/footswitch.py` | Stand-alone CLI to read or program the pedal (Python, stdlib only) |

## Releasing

Set the version in `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml` and `package.json`, then push a matching `vX.Y.Z` tag. The [release workflow](.github/workflows/release.yml) builds the installer and the portable exe and publishes them, with checksums, as a GitHub release.

## License

[MIT](LICENSE). Not affiliated with PCsensor or iKKEGOL.
