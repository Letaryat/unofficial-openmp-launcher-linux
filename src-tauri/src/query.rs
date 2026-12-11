//! Protokół query SA-MP / open.mp po UDP.
use serde::Serialize;
use std::net::IpAddr;
use std::time::{Duration, Instant};
use tokio::net::{lookup_host, UdpSocket};
use tokio::task::JoinSet;
use tokio::time::timeout;

#[derive(Serialize, Clone, Default)]
pub struct ServerStatus {
    pub addr: String,
    pub online: bool,
    pub hostname: String,
    pub players: u16,
    pub max_players: u16,
    pub gamemode: String,
    pub language: String,
    pub password: bool,
    pub ping_ms: u32,
}

#[derive(Serialize)]
pub struct Player {
    pub id: u8,
    pub nick: String,
    pub score: i32,
    pub ping: u32,
}

struct Reader<'a> { d: &'a [u8], p: usize }

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let s = self.d.get(self.p..self.p + n)?;
        self.p += n;
        Some(s)
    }
    fn u8(&mut self) -> Option<u8> { self.take(1).map(|b| b[0]) }
    fn u16(&mut self) -> Option<u16> { self.take(2).map(|b| u16::from_le_bytes([b[0], b[1]])) }
    fn u32(&mut self) -> Option<u32> { self.take(4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])) }
    fn i32(&mut self) -> Option<i32> { self.u32().map(|v| v as i32) }
    fn str32(&mut self) -> Option<String> {
        let n = self.u32()? as usize;
        self.take(n).map(decode)
    }
    fn str8(&mut self) -> Option<String> {
        let n = self.u8()? as usize;
        self.take(n).map(decode)
    }
}

fn decode(b: &[u8]) -> String {
    encoding_rs::WINDOWS_1250.decode(b).0.into_owned()
}

fn split_addr(addr: &str) -> Result<(String, u16), String> {
    let addr = addr.trim();

    if addr.is_empty() || addr.len() > 253 {
        return Err("Invalid server address".into());
    }

    let (host, port_str) = addr
        .rsplit_once(':')
        .ok_or("Missing server port")?;

    let host = host.trim();

    if host.is_empty()
        || host.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err("Invalid server hostname".into());
    }

    let port = port_str
        .parse::<u16>()
        .map_err(|_| "Invalid server port".to_string())?;

    if port == 0 {
        return Err("Server port cannot be zero".into());
    }

    // IPv4 address or hostname
    if host.parse::<std::net::Ipv4Addr>().is_err() {
        let valid_hostname = host
            .split('.')
            .all(|label| {
                !label.is_empty()
                    && label.len() <= 63
                    && label
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '-')
                    && !label.starts_with('-')
                    && !label.ends_with('-')
            });

        if !valid_hostname {
            return Err("Invalid server hostname".into());
        }
    }

    Ok((host.to_string(), port))
}

async fn request(addr: &str, opcode: u8) -> Result<(Vec<u8>, u32), String> {
    let (host, port) = split_addr(addr)?;
    let sa = lookup_host((host.as_str(), port))
        .await
        .map_err(|e| format!("DNS: {e}"))?
        .find(|a| a.is_ipv4())
        .ok_or("IPv4 is empty")?;
    let ip = match sa.ip() { IpAddr::V4(v) => v.octets(), _ => unreachable!() };

    let sock = UdpSocket::bind("0.0.0.0:0").await.map_err(|e| e.to_string())?;
    sock.connect(sa).await.map_err(|e| e.to_string())?;

    let mut pkt = Vec::with_capacity(11);
    pkt.extend_from_slice(b"SAMP");
    pkt.extend_from_slice(&ip);
    pkt.extend_from_slice(&port.to_le_bytes());
    pkt.push(opcode);

    let t = Instant::now();
    sock.send(&pkt).await.map_err(|e| e.to_string())?;
    let mut buf = vec![0u8; 16384];
    let n = timeout(Duration::from_millis(2500), sock.recv(&mut buf))
        .await
        .map_err(|_| "timeout".to_string())?
        .map_err(|e| e.to_string())?;
    let ping = t.elapsed().as_millis() as u32;

    if n < 11 || buf[10] != opcode {
        return Err("wrong server response".into());
    }
    Ok((buf[11..n].to_vec(), ping))
}

pub async fn server_info(addr: &str) -> ServerStatus {
    let mut st = ServerStatus { addr: addr.to_string(), ..Default::default() };
    if let Ok((data, ping)) = request(addr, b'i').await {
        let mut r = Reader { d: &data, p: 0 };
        let parsed = (|| {
            let pass = r.u8()? != 0;
            let players = r.u16()?;
            let max = r.u16()?;
            let host = r.str32()?;
            let gm = r.str32().unwrap_or_default();
            let lang = r.str32().unwrap_or_default();
            Some((pass, players, max, host, gm, lang))
        })();
        if let Some((pass, players, max, host, gm, lang)) = parsed {
            st.online = true;
            st.password = pass;
            st.players = players;
            st.max_players = max;
            st.hostname = host;
            st.gamemode = gm;
            st.language = lang;
            st.ping_ms = ping;
        }
    }
    st
}

pub async fn server_players(addr: &str) -> Result<Vec<Player>, String> {
    let (data, _) = request(addr, b'd').await?;
    let mut r = Reader { d: &data, p: 0 };
    let count = r.u16().ok_or("invalid frame")?;
    let mut out = Vec::new();
    for _ in 0..count {
        let p = (|| {
            Some(Player { id: r.u8()?, nick: r.str8()?, score: r.i32()?, ping: r.u32()? })
        })();
        match p { Some(p) => out.push(p), None => break }
    }
    Ok(out)
}

pub async fn many(addrs: Vec<String>) -> Vec<ServerStatus> {
    let mut set = JoinSet::new();
    for (i, a) in addrs.into_iter().enumerate() {
        set.spawn(async move { (i, server_info(&a).await) });
    }
    let mut res: Vec<(usize, ServerStatus)> = Vec::new();
    while let Some(Ok(x)) = set.join_next().await { res.push(x); }
    res.sort_by_key(|(i, _)| *i);
    res.into_iter().map(|(_, s)| s).collect()
}
