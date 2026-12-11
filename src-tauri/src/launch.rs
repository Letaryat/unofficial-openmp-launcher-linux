
use crate::{config, logger};
use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::process::{Command, Stdio};

fn pump<R: Read + Send + 'static>(r: R, tag: &'static str) {
    std::thread::spawn(move || {
        let mut br = BufReader::new(r);
        let mut buf = Vec::new();

        loop {
            buf.clear();

            match br.read_until(b'\n', &mut buf) {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    let line = String::from_utf8_lossy(&buf);
                    let line = line.trim_end();

                    if !line.is_empty() {
                        logger::info(&format!("[wine {tag}] {line}"));
                    }
                }
            }
        }
    });
}

pub fn run(host: &str, port: u16, nick: &str, password: &str) -> Result<(), String> {
    let cfg = config::load();
    let s = &cfg.settings;

    if !Path::new(&s.wine_path).is_file() {
        return Err(format!("Wine executable not found: '{}'", s.wine_path));
    }

    let launcher_dir = if s.launcher_dir.trim().is_empty() {
        s.game_dir.as_str()
    } else {
        s.launcher_dir.as_str()
    };

    if !Path::new(launcher_dir).join("omp-launcher.exe").is_file() {
        return Err(format!(
            "omp-launcher.exe not found in '{}'",
            launcher_dir
        ));
    }
    if nick.trim().is_empty() {
        return Err("Please enter a nickname".into());
    }

    let win_game_dir = format!("Z:{}", s.game_dir.replace('/', "\\"));

    let mut cmd = Command::new(&s.wine_path);

    cmd.current_dir(launcher_dir)
        .arg("./omp-launcher.exe")
        .args([
            "-h",
            host,
            "-p",
            &port.to_string(),
            "-n",
            nick,
            "-g",
            &win_game_dir,
        ]);

    if !password.is_empty() {
        cmd.args(["-z", password]);
    }

    if !s.wine_prefix.is_empty() {
        cmd.env("WINEPREFIX", &s.wine_prefix);
    }

    if !s.winedebug.is_empty() {
        cmd.env("WINEDEBUG", &s.winedebug);
    }

    if s.winefsync {
        cmd.env("WINEFSYNC", "1");
    }

    if !s.dll_overrides.is_empty() {
        cmd.env("WINEDLLOVERRIDES", &s.dll_overrides);
    }

    if s.dxvk_frame_rate > 0 {
        cmd.env("DXVK_FRAME_RATE", s.dxvk_frame_rate.to_string());
    }

    if !s.dxvk_hud.is_empty() {
        cmd.env("DXVK_HUD", &s.dxvk_hud);
    }

    for line in s.extra_env.lines() {
        if let Some((k, v)) = line.split_once('=') {
            if !k.trim().is_empty() {
                cmd.env(k.trim(), v.trim());
            }
        }
    }

    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    logger::info(&format!(
        "Starting: {} omp-launcher.exe -h {host} -p {port} -n {nick} -g {win_game_dir}{}",
        s.wine_path,
        if password.is_empty() { "" } else { " -z ***" }
    ));

    let mut child = cmd.spawn().map_err(|e| {
        let m = format!("Failed to start Wine: {e}");
        logger::error(&m);
        m
    })?;

    if let Some(o) = child.stdout.take() {
        pump(o, "out");
    }

    if let Some(e) = child.stderr.take() {
        pump(e, "err");
    }

    std::thread::spawn(move || match child.wait() {
        Ok(st) => logger::info(&format!("Wine process exited: {st}")),
        Err(e) => logger::error(&format!("Failed to wait for the Wine process: {e}")),
    });

    Ok(())
}
