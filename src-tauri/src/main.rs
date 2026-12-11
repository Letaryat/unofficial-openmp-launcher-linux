
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod launch;
mod logger;
mod query;

use config::Config;
use serde::Serialize;
use serde_json::Value;
use std::path::PathBuf;

#[derive(Serialize, Default)]
struct ListedServer {
    ip: String,
    hostname: String,
    players: u32,
    max_players: u32,
    gamemode: String,
    language: String,
    password: bool,
    version: String,
    omp: bool,
}

fn jstr(v: &Value, keys: &[&str]) -> String {
    for k in keys {
        if let Some(x) = v.get(*k) {
            if let Some(s) = x.as_str() {
                return s.to_string();
            }
        }
    }
    String::new()
}

fn jnum(v: &Value, keys: &[&str]) -> u32 {
    for k in keys {
        match v.get(*k) {
            Some(Value::Number(n)) => return n.as_u64().unwrap_or(0) as u32,
            Some(Value::String(s)) => {
                if let Ok(n) = s.parse() {
                    return n;
                }
            }
            _ => {}
        }
    }
    0
}

fn jbool(v: &Value, keys: &[&str]) -> bool {
    for k in keys {
        match v.get(*k) {
            Some(Value::Bool(b)) => return *b,
            Some(Value::Number(n)) => return n.as_i64().unwrap_or(0) != 0,
            Some(Value::String(s)) => return s == "1" || s.eq_ignore_ascii_case("true"),
            _ => {}
        }
    }
    false
}

#[tauri::command]
fn get_config() -> Config {
    config::load()
}

#[tauri::command]
fn save_config(config: Config) -> Result<(), String> {
    config::save(&config)
}

#[tauri::command]
async fn query_servers(addrs: Vec<String>) -> Vec<query::ServerStatus> {
    query::many(addrs).await
}

#[tauri::command]
async fn query_players(addr: String) -> Result<Vec<query::Player>, String> {
    query::server_players(&addr).await.map_err(|e| {
        logger::warn(&format!("query_players {addr}: {e}"));
        e
    })
}

#[tauri::command]
async fn fetch_server_list() -> Result<Vec<ListedServer>, String> {
    let res = reqwest::get("https://api.open.mp/servers")
        .await
        .map_err(|e| {
            logger::error(&format!("Server list request failed: {e}"));
            e.to_string()
        })?;

    let val: Value = res.json().await.map_err(|e| {
        logger::error(&format!("Server list JSON parsing failed: {e}"));
        e.to_string()
    })?;

    let arr: Vec<Value> = match &val {
        Value::Array(a) => a.clone(),
        Value::Object(o) => o
            .get("servers")
            .and_then(|s| s.as_array())
            .cloned()
            .unwrap_or_default(),
        _ => Vec::new(),
    };

    if arr.is_empty() {
        logger::warn("Server list is empty or has an invalid format");
    }

    Ok(arr
        .iter()
        .map(|v| ListedServer {
            ip: jstr(v, &["ip", "address"]),
            hostname: jstr(v, &["hn", "hostname", "name"]),
            players: jnum(v, &["pc", "players"]),
            max_players: jnum(v, &["pm", "maxplayers", "max_players"]),
            gamemode: jstr(v, &["gm", "gamemode"]),
            language: jstr(v, &["la", "language"]),
            password: jbool(v, &["pa", "password"]),
            version: jstr(v, &["vn", "version"]),
            omp: jbool(v, &["omp"]),
        })
        .collect())
}

#[tauri::command]
fn detect_wine() -> Vec<String> {
    let mut found = Vec::new();
    let home = dirs::home_dir().unwrap_or_default();

    let globs: Vec<(PathBuf, &str)> = vec![
        (home.join(".local/share/lutris/runners/wine"), "bin/wine"),
        (home.join(".local/share/Steam/compatibilitytools.d"), "files/bin/wine"),
        (home.join(".steam/root/compatibilitytools.d"), "files/bin/wine"),
    ];

    for (dir, rel) in globs {
        if let Ok(rd) = std::fs::read_dir(dir) {
            for e in rd.flatten() {
                let p = e.path().join(rel);
                if p.is_file() {
                    found.push(p.to_string_lossy().into_owned());
                }
            }
        }
    }

    for p in ["/usr/bin/wine", "/usr/local/bin/wine"] {
        if std::path::Path::new(p).is_file() {
            found.push(p.into());
        }
    }

    found.sort();
    found
}

#[tauri::command]
fn connect(addr: String, nick: String, password: String) -> Result<(), String> {
    let (host, port) = addr.rsplit_once(':').ok_or("Invalid IP")?;
    let port: u16 = port.parse().map_err(|_| "Invalid port".to_string())?;

    launch::run(host, port, &nick, &password).map_err(|e| {
        logger::error(&e);
        e
    })
}

#[tauri::command]
fn read_log() -> String {
    let s = std::fs::read_to_string(logger::log_path()).unwrap_or_default();
    let keep = 200_000;

    if s.len() > keep {
        let mut i = s.len() - keep;
        while !s.is_char_boundary(i) {
            i += 1;
        }
        s[i..].to_string()
    } else {
        s
    }
}

#[tauri::command]
fn clear_log() {
    let _ = std::fs::write(logger::log_path(), "");
}

#[tauri::command]
fn omp_launcher_exists(dir: String) -> bool {
    let dir = dir.trim();
    !dir.is_empty() && PathBuf::from(dir).join("omp-launcher.exe").is_file()
}

async fn omp_launcher_url() -> String {
    const FALLBACK: &str =
        "https://github.com/openmultiplayer/launcher/releases/latest/download/omp-launcher.exe";

    let client = match reqwest::Client::builder()
        .user_agent("unofficial-omp-launcher")
        .build()
    {
        Ok(c) => c,
        Err(_) => return FALLBACK.to_string(),
    };

    let resp = match client
        .get("https://api.github.com/repos/openmultiplayer/launcher/releases/latest")
        .send()
        .await
    {
        Ok(r) => r,
        Err(_) => return FALLBACK.to_string(),
    };

    let val: Value = match resp.json().await {
        Ok(v) => v,
        Err(_) => return FALLBACK.to_string(),
    };

    if let Some(assets) = val.get("assets").and_then(|a| a.as_array()) {
        for a in assets {
            if a.get("name").and_then(|n| n.as_str()) == Some("omp-launcher.exe") {
                if let Some(url) = a.get("browser_download_url").and_then(|u| u.as_str()) {
                    return url.to_string();
                }
            }
        }
    }

    FALLBACK.to_string()
}

#[tauri::command]
async fn install_omp_launcher(dir: String) -> Result<String, String> {
    let dir = dir.trim();

    if dir.is_empty() {
        return Err("Destination folder is empty".into());
    }

    let target_dir = PathBuf::from(dir);
    std::fs::create_dir_all(&target_dir)
        .map_err(|e| format!("Failed to create directories: {e}"))?;

    let target_file = target_dir.join("omp-launcher.exe");

    if target_file.is_file() {
        return Ok(format!(
            "omp-launcher.exe already exists: {}",
            target_file.display()
        ));
    }

    let url = omp_launcher_url().await;

    let client = reqwest::Client::builder()
        .user_agent("unofficial-omp-launcher")
        .build()
        .map_err(|e| format!("Failed to create HTTP client: {e}"))?;

    let response = client
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("Failed to download omp-launcher.exe: {e}"))?
        .error_for_status()
        .map_err(|e| format!("The server returned an error: {e}"))?;

    let bytes = response
        .bytes()
        .await
        .map_err(|e| format!("Failed to read the downloaded data: {e}"))?;

    if bytes.is_empty() {
        return Err("The downloaded file is empty".into());
    }

    let temp_file = target_dir.join("omp-launcher.exe.tmp");

    std::fs::write(&temp_file, &bytes)
        .map_err(|e| format!("Failed to write the file: {e}"))?;

    std::fs::rename(&temp_file, &target_file)
        .map_err(|e| format!("Failed to move the file into place: {e}"))?;

    logger::info(&format!(
        "Downloaded omp-launcher.exe to {}",
        target_file.display()
    ));

    Ok(format!(
        "Downloaded omp-launcher.exe: {}",
        target_file.display()
    ))
}

#[tauri::command]
async fn install_omp_dll() -> Result<String, String> {
    use std::path::PathBuf;

    const URL: &str = "https://assets.open.mp/omp-client.dll";

    let cfg = config::load();

    if cfg.settings.wine_prefix.is_empty() {
        return Err("WINEPREFIX is not configured".into());
    }

    let prefix = PathBuf::from(&cfg.settings.wine_prefix);

    if !prefix.is_dir() {
        return Err(format!(
            "WINEPREFIX does not exist: {}",
            prefix.display()
        ));
    }

    let home = dirs::home_dir().ok_or("Unable to locate the home directory")?;

    let username = home
        .file_name()
        .ok_or("Unable to determine the username")?;

    let target_dir = prefix
        .join("drive_c")
        .join("users")
        .join(username)
        .join("AppData")
        .join("Local")
        .join("mp.open.launcher")
        .join("omp");

    let target_file = target_dir.join("omp-client.dll");

    // Skip the download if the file already exists.
    if target_file.is_file() {
        return Ok(format!(
            "DLL already exists: {}",
            target_file.display()
        ));
    }

    // Create the entire directory structure.
    std::fs::create_dir_all(&target_dir)
        .map_err(|e| format!("Failed to create directories: {e}"))?;

    // Download the DLL.
    let response = reqwest::get(URL)
        .await
        .map_err(|e| format!("Failed to download the DLL: {e}"))?
        .error_for_status()
        .map_err(|e| format!("The server returned an error: {e}"))?;

    let bytes = response
        .bytes()
        .await
        .map_err(|e| format!("Failed to read the DLL data: {e}"))?;

    if bytes.is_empty() {
        return Err("The downloaded file is empty".into());
    }

    // Write to a temporary file to prevent a corrupted DLL
    // from being left behind if the operation fails.
    let temp_file = target_dir.join("omp-client.dll.tmp");

    std::fs::write(&temp_file, &bytes)
        .map_err(|e| format!("Failed to write the DLL: {e}"))?;

    std::fs::rename(&temp_file, &target_file)
        .map_err(|e| format!("Failed to move the DLL into place: {e}"))?;

    Ok(format!(
        "Successfully downloaded omp-client.dll: {}",
        target_file.display()
    ))
}

fn main() {
    logger::init();

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            get_config,
            save_config,
            query_servers,
            query_players,
            fetch_server_list,
            detect_wine,
            connect,
            read_log,
            clear_log,
            omp_launcher_exists,
            install_omp_launcher,
            install_omp_dll
        ])
        .run(tauri::generate_context!())
        .unwrap_or_else(|e| {
            logger::error(&format!("Tauri application error: {e}"));
        });
}
