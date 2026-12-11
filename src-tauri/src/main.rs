
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod launch;
mod logger;
mod query;

use config::Config;
use serde::Serialize;
use serde_json::Value;
use std::path::PathBuf;
use std::time::Duration;
use sha2::{Digest, Sha256};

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

#[derive(serde::Deserialize)]
struct GithubRelease {
    assets: Vec<GithubAsset>,
}

#[derive(serde::Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
    digest: Option<String>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct LauncherMetadata {
    version: String,
    omp_plugin_checksum: String,
    omp_plugin_download: String,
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


fn http_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent("unofficial-omp-launcher")
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(60))
        .build()
        .map_err(|e| format!("Failed to create HTTP client: {e}"))
}

async fn download_verified_github_asset(
    client: &reqwest::Client,
    asset_name: &str,
) -> Result<Vec<u8>, String> {
    // Fetch the latest GitHub release metadata.
    let release: GithubRelease = client
        .get("https://api.github.com/repos/openmultiplayer/launcher/releases/latest")
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| format!("Failed to fetch GitHub release: {e}"))?
        .error_for_status()
        .map_err(|e| format!("GitHub API error: {e}"))?
        .json()
        .await
        .map_err(|e| format!("Failed to parse GitHub release: {e}"))?;

    // Find the requested asset.
    let asset = release
        .assets
        .iter()
        .find(|a| a.name == asset_name)
        .ok_or("Asset not found in the latest GitHub release")?;

    // Get the SHA-256 digest provided by GitHub.
    let expected_hash = asset
        .digest
        .as_deref()
        .and_then(|d| d.strip_prefix("sha256:"))
        .ok_or("GitHub SHA-256 digest is unavailable")?;

    if expected_hash.len() != 64
        || !expected_hash.chars().all(|c| c.is_ascii_hexdigit())
    {
        return Err("GitHub returned an invalid SHA-256 digest".into());
    }

    // Validate the download URL.
    let url = reqwest::Url::parse(&asset.browser_download_url)
        .map_err(|e| format!("Invalid download URL: {e}"))?;

    if url.scheme() != "https"
        || url.host_str() != Some("github.com")
    {
        return Err("Unexpected GitHub download URL".into());
    }

    // Download the asset.
    let bytes = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Failed to download asset: {e}"))?
        .error_for_status()
        .map_err(|e| format!("Asset download error: {e}"))?
        .bytes()
        .await
        .map_err(|e| format!("Failed to read downloaded asset: {e}"))?;

    if bytes.is_empty() {
        return Err("Downloaded asset is empty".into());
    }

    // Calculate the actual SHA-256 hash.
    let actual_hash = format!("{:x}", Sha256::digest(&bytes));

    // Compare the downloaded file with GitHub's digest.
    if !actual_hash.eq_ignore_ascii_case(expected_hash) {
        return Err(format!(
            "SHA-256 verification failed for {asset_name}"
        ));
    }

    logger::info(&format!(
        "SHA-256 verification successful for {asset_name}"
    ));

    Ok(bytes.to_vec())
}


#[tauri::command]
fn get_config() -> Config {
    config::load()
}

#[tauri::command]
fn save_config(config: Config) -> Result<(), String> {
    if !config.settings.wine_path.trim().is_empty() {
        config::validate_wine_path(&config.settings.wine_path)?;
    }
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
    let client = http_client()?;
    let res = client
        .get("https://api.open.mp/servers")
        .send()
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

fn default_omp_dll_dir() -> Result<PathBuf, String> {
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

    Ok(prefix
        .join("drive_c")
        .join("users")
        .join(username)
        .join("AppData")
        .join("Local")
        .join("mp.open.launcher")
        .join("omp"))
}

#[tauri::command]
fn omp_dll_dir() -> Result<String, String> {
    default_omp_dll_dir().map(|p| p.to_string_lossy().into_owned())
}

#[tauri::command]
fn omp_dll_exists(dir: String) -> bool {
    let dir = dir.trim();
    !dir.is_empty() && PathBuf::from(dir).join("omp-client.dll").is_file()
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

    // Create HTTP client.
    let client = http_client()?;

    // Download and verify the latest launcher.
    let bytes = download_verified_github_asset(
        &client,
        "omp-launcher.exe",
    )
    .await?;

    // Save to a temporary file first.
    let temp_file = target_dir.join("omp-launcher.exe.tmp");

    std::fs::write(&temp_file, &bytes)
        .map_err(|e| format!("Failed to write the temporary file: {e}"))?;

    // Move the verified file into its final location.
    std::fs::rename(&temp_file, &target_file)
        .map_err(|e| format!("Failed to move the file into place: {e}"))?;

    logger::info(&format!(
        "Downloaded and verified omp-launcher.exe: {}",
        target_file.display()
    ));

    Ok(format!(
        "Successfully downloaded and verified omp-launcher.exe: {}",
        target_file.display()
    ))
}



#[tauri::command]
async fn install_omp_dll(dir: String) -> Result<String, String> {
    let dir = dir.trim();

    if dir.is_empty() {
        return Err("Destination folder is empty".into());
    }

    let target_dir = PathBuf::from(dir);
    let target_file = target_dir.join("omp-client.dll");

    if target_file.is_file() {
        return Ok(format!(
            "DLL already exists: {}",
            target_file.display()
        ));
    }

    std::fs::create_dir_all(&target_dir)
        .map_err(|e| format!("Failed to create directories: {e}"))?;

    let client = http_client()?;

    // Fetch official open.mp launcher metadata.
    let metadata: LauncherMetadata = client
        .get("https://api.open.mp/launcher")
        .send()
        .await
        .map_err(|e| format!("Failed to fetch launcher metadata: {e}"))?
        .error_for_status()
        .map_err(|e| format!("Launcher API error: {e}"))?
        .json()
        .await
        .map_err(|e| format!("Failed to parse launcher metadata: {e}"))?;

    // Validate the download URL.
    let url = reqwest::Url::parse(&metadata.omp_plugin_download)
        .map_err(|e| format!("Invalid DLL download URL: {e}"))?;

    if url.scheme() != "https"
        || url.host_str() != Some("assets.open.mp")
    {
        return Err("Unexpected DLL download URL".into());
    }

    // Validate the MD5 checksum format.
    let expected_hash = metadata.omp_plugin_checksum.trim();

    if expected_hash.len() != 32
        || !expected_hash.chars().all(|c| c.is_ascii_hexdigit())
    {
        return Err("Invalid MD5 checksum provided by open.mp".into());
    }

    // Download the DLL.
    let bytes = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Failed to download the DLL: {e}"))?
        .error_for_status()
        .map_err(|e| format!("DLL download error: {e}"))?
        .bytes()
        .await
        .map_err(|e| format!("Failed to read DLL data: {e}"))?;

    if bytes.is_empty() {
        return Err("Downloaded DLL is empty".into());
    }

    // Verify the downloaded DLL using the official MD5 checksum.
    let actual_hash = format!("{:x}", md5::compute(&bytes));

    if !actual_hash.eq_ignore_ascii_case(expected_hash) {
        return Err("DLL MD5 verification failed".into());
    }

    logger::info(&format!(
        "DLL checksum verification successful (open.mp version {})",
        metadata.version
    ));

    // Save the verified DLL using the filename expected by the application.
    let temp_file = target_dir.join("omp-client.dll.tmp");

    std::fs::write(&temp_file, &bytes)
        .map_err(|e| format!("Failed to write the DLL: {e}"))?;

    std::fs::rename(&temp_file, &target_file)
        .map_err(|e| format!("Failed to move the DLL into place: {e}"))?;

    logger::info(&format!(
        "Downloaded omp-client.dll to {}",
        target_file.display()
    ));

    Ok(format!(
        "Successfully downloaded and verified omp-client.dll (open.mp version {}): {}",
        metadata.version,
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
            omp_dll_dir,
            omp_dll_exists,
            install_omp_dll
        ])
        .run(tauri::generate_context!())
        .unwrap_or_else(|e| {
            logger::error(&format!("Tauri application error: {e}"));
        });
}
