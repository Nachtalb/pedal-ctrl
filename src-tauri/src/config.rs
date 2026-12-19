use serde::{Deserialize, Serialize};
use std::{fs, path::Path};

/// Modifier bits: 1 Ctrl, 2 Shift, 4 Alt, 8 Win.
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Action {
    /// Swallow the pedal (useful to disable a pedal in one app).
    Nothing,
    Key {
        vk: u16,
        mods: u8,
        #[serde(default)]
        press: Press,
        /// With `Hold`: repeat the key while held, like a real keyboard.
        #[serde(default)]
        repeat: bool,
    },
    Macro {
        id: String,
    },
    /// Opens a program, file, folder or URL.
    Run {
        path: String,
        #[serde(default)]
        args: String,
    },
}

/// How a key action follows the pedal.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Press {
    /// Down while the pedal is down.
    #[default]
    Hold,
    /// One quick press and release per pedal press.
    Tap,
    /// First pedal press holds the key down, the next one releases it.
    Toggle,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct AppAction {
    pub exe: String,
    pub action: Action,
    /// PNG data URL captured when the app was picked, so it shows while the app is closed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
}

/// The mode follows from what is set: only `global` = global, both = global + apps,
/// only `apps` = apps only. An app entry always wins over `global`.
#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct PedalConfig {
    pub global: Option<Action>,
    pub apps: Vec<AppAction>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Step {
    /// Held for the whole step: pressed first in order, released last in reverse.
    #[serde(default, alias = "keys")]
    pub hold: Vec<u16>,
    /// Pressed and released one after another while `hold` is down.
    #[serde(default)]
    pub taps: Vec<u16>,
    /// Wait before this step, in ms.
    pub delay: u32,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Macro {
    pub id: String,
    pub name: String,
    pub steps: Vec<Step>,
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Config {
    pub pedals: [PedalConfig; 3],
    pub macros: Vec<Macro>,
}

impl Config {
    pub fn load(path: &Path) -> Self {
        fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        fs::write(path, json).map_err(|e| e.to_string())
    }

    pub fn resolve(&self, exe: &str, pedal: usize) -> Option<Action> {
        let p = &self.pedals[pedal];
        p.apps
            .iter()
            .find(|a| a.exe.eq_ignore_ascii_case(exe))
            .map(|a| a.action.clone())
            .or_else(|| p.global.clone())
    }

    pub fn macro_steps(&self, id: &str) -> Option<Vec<Step>> {
        self.macros
            .iter()
            .find(|m| m.id == id)
            .map(|m| m.steps.clone())
    }
}
