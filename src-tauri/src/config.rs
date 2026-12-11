
use serde::{Deserialize, Serialize};
use crate::logger;

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Settings {
    pub game_dir: String,
    pub launcher_dir: String,
    pub wine_path: String,
    pub wine_prefix: String,
    pub winefsync: bool,
    pub winedebug: String,
    pub dll_overrides: String,
    pub dxvk_frame_rate: u32, // 0 = disabled
    pub dxvk_hud: String,     // e.g. "fps"; empty = disabled
    pub extra_env: String,    // KEY=VALUE, one entry per line
}

impl Default for Settings {
    fn default() -> Self {
        let prefix = dirs::home_dir()
            .map(|h| h.join(".wine").to_string_lossy().into_owned())
            .unwrap_or_default();

        Self {
            game_dir: String::new(),
            launcher_dir: String::new(),
            wine_path: String::new(),
            wine_prefix: prefix,
            winefsync: true,
            winedebug: "-all".into(),
            dll_overrides: "d3d9=n,b".into(),
            dxvk_frame_rate: 0,
            dxvk_hud: String::new(),
            extra_env: String::new(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Favorite {
    pub addr: String, // host:port
    pub nick: String,
    pub password: String,
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Config {
    #[serde(default = "default_language")]
    pub language: String,
    pub setup_done: bool,
    pub default_nick: String,
    pub settings: Settings,
    pub favorites: Vec<Favorite>,
}

fn default_language() -> String {
    "en".into()
}

fn path() -> std::path::PathBuf {
    logger::app_dir().join("config.json")
}

pub fn load() -> Config {
    match std::fs::read_to_string(path()) {
        Ok(s) => serde_json::from_str(&s).unwrap_or_else(|e| {
            logger::error(&format!("config.json is corrupted: {e}"));
            Config::default()
        }),
        Err(_) => Config::default(),
    }
}

pub fn save(cfg: &Config) -> Result<(), String> {
    let s = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;

    std::fs::write(path(), s).map_err(|e| {
        logger::error(&format!("Failed to save configuration: {e}"));
        e.to_string()
    })
}
