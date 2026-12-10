use std::fs::{create_dir_all, OpenOptions, File};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

static LOG: OnceLock<Mutex<File>> = OnceLock::new();

pub fn app_dir() -> PathBuf {
    let d = dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("unofficial-omp-launcher");
    let _ = create_dir_all(&d);
    d
}

pub fn log_path() -> PathBuf {
    app_dir().join("launcher.log")
}

pub fn init() {
    if let Ok(f) = OpenOptions::new().create(true).append(true).open(log_path()) {
        let _ = LOG.set(Mutex::new(f));
    }
    std::panic::set_hook(Box::new(|info| write("PANIC", &info.to_string())));
    info("=== launcher started ===");
}

pub fn write(level: &str, msg: &str) {
    if let Some(m) = LOG.get() {
        if let Ok(mut f) = m.lock() {
            let _ = writeln!(
                f,
                "[{}] {:<5} {}",
                chrono::Local::now().format("%Y-%m-%d %H:%M:%S"),
                level,
                msg
            );
        }
    }
}

pub fn info(msg: &str) { write("INFO", msg) }
pub fn warn(msg: &str) { write("WARN", msg) }
pub fn error(msg: &str) { write("ERROR", msg) }
