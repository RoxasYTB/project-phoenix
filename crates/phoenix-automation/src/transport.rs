use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

pub const DIR_NAME: &str = "discord-phoenix-automation";
const REPLY_TIMEOUT: Duration = Duration::from_secs(120);
const IDLE: Duration = Duration::from_secs(120);
const PASSIVE: [&str; 3] = ["state", "logs", "ping"];
pub const ADDR_ENV: &str = "PHX_AUTOMATION_ADDR";
const MAX_LINE: u64 = 1 << 20;

pub struct Request {
    pub tool: String,
    pub args: Value,
    reply: Sender<Result<Value, String>>,
}

impl Request {
    pub fn reply(self, r: Result<Value, String>) {
        let _ = self.reply.send(r);
    }
}

struct Lease {
    owner: String,
    active: Instant,
}

pub struct Server {
    rx: UnboundedReceiver<Request>,
    pub socket: PathBuf,
    token_file: PathBuf,
}

impl Server {
    pub fn try_next(&mut self) -> Option<Request> {
        self.rx.try_recv().ok()
    }

    pub async fn next(&mut self) -> Option<Request> {
        futures::StreamExt::next(&mut self.rx).await
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.socket);
        let _ = std::fs::remove_file(&self.token_file);
    }
}

pub fn dir() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).filter(|p| p.is_absolute())?;
    Some(base.join(DIR_NAME))
}

pub fn token_path(socket: &Path) -> PathBuf {
    socket.with_extension("token")
}

fn random_token() -> std::io::Result<String> {
    let mut buf = [0u8; 32];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut buf)?;
    Ok(buf.iter().map(|b| format!("{b:02x}")).collect())
}

fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

pub fn addr_from_env() -> Option<PathBuf> {
    std::env::var_os(ADDR_ENV).map(PathBuf::from).filter(|p| p.is_absolute())
}

pub fn start(name: &str) -> std::io::Result<Server> {
    let dir = dir().ok_or_else(|| std::io::Error::other("XDG_RUNTIME_DIR is not set"))?;
    start_at(dir.join(format!("{name}.sock")))
}

pub fn start_at(socket: PathBuf) -> std::io::Result<Server> {
    let dir = socket.parent().ok_or_else(|| std::io::Error::other("the socket path has no parent directory"))?;
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
    let token_file = token_path(&socket);
    if UnixStream::connect(&socket).is_ok() {
        return Err(std::io::Error::new(std::io::ErrorKind::AddrInUse, format!("{} is already served", socket.display())));
    }
    let _ = std::fs::remove_file(&socket);
    let token = random_token()?;
    let _ = std::fs::remove_file(&token_file);
    std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&token_file)?.write_all(token.as_bytes())?;
    let listener = UnixListener::bind(&socket)?;
    std::fs::set_permissions(&socket, std::fs::Permissions::from_mode(0o600))?;
    let (tx, rx) = unbounded();
    let lease = Arc::new(Mutex::new(None::<Lease>));
    std::thread::Builder::new().name("automation-listen".into()).spawn(move || {
        for stream in listener.incoming().flatten() {
            let (tx, token, lease) = (tx.clone(), token.clone(), lease.clone());
            let _ = std::thread::Builder::new().name("automation-conn".into()).spawn(move || serve(stream, &tx, &token, &lease));
        }
    })?;
    tracing::warn!(socket = %socket.display(), "automation server listening");
    Ok(Server { rx, socket, token_file })
}

fn claim(lease: &Mutex<Option<Lease>>, session: &str, tool: &str) -> Result<(), String> {
    claim_at(lease, session, tool, Instant::now())
}

fn claim_at(lease: &Mutex<Option<Lease>>, session: &str, tool: &str, now: Instant) -> Result<(), String> {
    let mut l = lease.lock().unwrap_or_else(|e| e.into_inner());
    if l.as_ref().is_some_and(|cur| now.saturating_duration_since(cur.active) >= IDLE) {
        *l = None;
    }
    match l.as_mut() {
        Some(cur) if cur.owner != session => {
            let left = IDLE.saturating_sub(now.saturating_duration_since(cur.active));
            Err(format!("instance busy: another session holds it, it frees after {} s without use", left.as_secs().max(1)))
        }
        _ if tool == "release" => {
            *l = None;
            Ok(())
        }
        Some(cur) => {
            if !PASSIVE.contains(&tool) {
                cur.active = now;
            }
            Ok(())
        }
        None => {
            *l = Some(Lease { owner: session.to_owned(), active: now });
            Ok(())
        }
    }
}

fn serve(stream: UnixStream, tx: &UnboundedSender<Request>, token: &str, lease: &Mutex<Option<Lease>>) {
    let Ok(mut out) = stream.try_clone() else { return };
    let mut reader = BufReader::new(stream.take(u64::MAX));
    let mut line = String::new();
    loop {
        line.clear();
        reader.get_mut().set_limit(MAX_LINE);
        match reader.read_line(&mut line) {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }
        let msg: Value = serde_json::from_str(&line).unwrap_or(Value::Null);
        let id = msg.get("id").cloned().unwrap_or(Value::Null);
        let reply = handle(&msg, tx, token, lease);
        let body = match reply {
            Ok(v) => json!({ "id": id, "ok": true, "result": v }),
            Err(e) => json!({ "id": id, "ok": false, "error": e }),
        };
        let mut text = body.to_string();
        text.push('\n');
        if out.write_all(text.as_bytes()).is_err() {
            return;
        }
    }
}

pub const OFF: &str = "automation is turned off: enable it in User Settings > Developer, or start Phoenix with PHX_AUTOMATION=1";

fn handle(msg: &Value, tx: &UnboundedSender<Request>, token: &str, lease: &Mutex<Option<Lease>>) -> Result<Value, String> {
    if !crate::allowed() {
        return Err(OFF.into());
    }
    let given = msg.get("token").and_then(Value::as_str).unwrap_or_default();
    if !same(given, token) {
        return Err("bad token".into());
    }
    let tool = msg.get("tool").and_then(Value::as_str).ok_or("missing tool")?.to_owned();
    let session = msg.get("session").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or("anonymous");
    claim(lease, session, &tool)?;
    if tool == "release" {
        return Ok(json!({ "released": true }));
    }
    let args = msg.get("args").cloned().unwrap_or_else(|| json!({}));
    let (reply, wait) = channel();
    tx.unbounded_send(Request { tool, args, reply }).map_err(|_| "Phoenix is shutting down".to_string())?;
    wait.recv_timeout(REPLY_TIMEOUT).map_err(|_| "Phoenix did not answer in time".to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_comparison_needs_an_exact_match() {
        assert!(same("abc", "abc"));
        assert!(!same("abc", "abd"));
        assert!(!same("abc", "abcd"));
        assert!(!same("", "a"));
    }

    #[test]
    fn requests_are_refused_while_automation_is_off() {
        if crate::enabled() {
            return;
        }
        crate::set_allowed(false);
        let (tx, _rx) = unbounded();
        let l = Mutex::new(None);
        let msg = json!({ "token": "t", "tool": "state" });
        assert_eq!(handle(&msg, &tx, "t", &l), Err(OFF.to_string()));
    }

    #[test]
    fn a_lease_keeps_other_sessions_out_until_released() {
        let l = Mutex::new(None);
        assert!(claim(&l, "a", "click").is_ok());
        assert!(claim(&l, "a", "click").is_ok());
        assert!(claim(&l, "b", "click").is_err());
        assert!(claim(&l, "b", "release").is_err());
        assert!(claim(&l, "a", "release").is_ok());
        assert!(claim(&l, "b", "click").is_ok());
    }

    #[test]
    fn a_keepalive_does_not_hold_the_lease_forever() {
        let l = Mutex::new(None);
        let t0 = Instant::now();
        assert!(claim_at(&l, "a", "click", t0).is_ok());
        for s in (10..=110).step_by(10) {
            assert!(claim_at(&l, "a", "state", t0 + Duration::from_secs(s)).is_ok());
            assert!(claim_at(&l, "b", "click", t0 + Duration::from_secs(s)).is_err());
        }
        assert!(claim_at(&l, "b", "click", t0 + IDLE).is_ok());
        assert!(claim_at(&l, "a", "state", t0 + IDLE).is_err());
    }

    #[test]
    fn real_use_keeps_the_lease() {
        let l = Mutex::new(None);
        let t0 = Instant::now();
        assert!(claim_at(&l, "a", "click", t0).is_ok());
        assert!(claim_at(&l, "a", "ui_tree", t0 + Duration::from_secs(100)).is_ok());
        assert!(claim_at(&l, "b", "click", t0 + Duration::from_secs(200)).is_err());
        assert!(claim_at(&l, "b", "click", t0 + Duration::from_secs(220)).is_ok());
    }
}
