use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::{URL_SAFE, URL_SAFE_NO_PAD};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

pub const ORIGIN: &str = "https://discord.com";
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FidoError {
    NoDevice,
    Unsupported,
    Timeout,
    NoCredential,
    PinRequired,
    Cancelled,
    Device(u8),
    Io(String),
    Protocol(String),
}

impl std::fmt::Display for FidoError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoDevice => f.write_str("no security key found"),
            Self::Unsupported => f.write_str("security keys are not supported on this system"),
            Self::Timeout => f.write_str("the security key was not touched in time"),
            Self::NoCredential => f.write_str("this security key is not registered for the account"),
            Self::PinRequired => f.write_str("the security key asks for a PIN"),
            Self::Cancelled => f.write_str("cancelled"),
            Self::Device(c) => write!(f, "security key error 0x{c:02x}"),
            Self::Io(e) => write!(f, "security key I/O error: {e}"),
            Self::Protocol(e) => write!(f, "security key protocol error: {e}"),
        }
    }
}

impl std::error::Error for FidoError {}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Request {
    pub challenge: String,
    pub rp_id: String,
    pub allow: Vec<Vec<u8>>,
    pub user_verification: String,
    pub timeout: Option<Duration>,
}

fn b64(v: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(v)
}

fn unb64(s: &str) -> Option<Vec<u8>> {
    URL_SAFE_NO_PAD.decode(s.trim_end_matches('=')).ok().or_else(|| URL_SAFE.decode(s).ok())
}

pub fn parse_request(options: &str) -> Result<Request, FidoError> {
    let v: Value = serde_json::from_str(options).map_err(|e| FidoError::Protocol(e.to_string()))?;
    let pk = v.get("publicKey").unwrap_or(&v);
    let challenge = pk.get("challenge").and_then(Value::as_str).ok_or_else(|| FidoError::Protocol("missing challenge".into()))?.to_owned();
    let allow = pk
        .get("allowCredentials")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(|c| c.get("id").and_then(Value::as_str).and_then(unb64)).collect())
        .unwrap_or_default();
    Ok(Request {
        challenge,
        rp_id: pk.get("rpId").and_then(Value::as_str).unwrap_or("discord.com").to_owned(),
        allow,
        user_verification: pk.get("userVerification").and_then(Value::as_str).unwrap_or("preferred").to_owned(),
        timeout: pk.get("timeout").and_then(Value::as_u64).map(Duration::from_millis),
    })
}

pub fn client_data(challenge: &str, origin: &str) -> Vec<u8> {
    let challenge = unb64(challenge).map(|c| b64(&c)).unwrap_or_else(|| challenge.to_owned());
    format!(r#"{{"type":"webauthn.get","challenge":"{challenge}","origin":"{origin}","crossOrigin":false}}"#).into_bytes()
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Assertion {
    pub credential_id: Vec<u8>,
    pub auth_data: Vec<u8>,
    pub signature: Vec<u8>,
    pub user_handle: Option<Vec<u8>>,
}

pub fn credential_json(a: &Assertion, client_data: &[u8]) -> String {
    let id = b64(&a.credential_id);
    json!({
        "authenticatorAttachment": "cross-platform",
        "clientExtensionResults": {},
        "id": id,
        "rawId": id,
        "response": {
            "authenticatorData": b64(&a.auth_data),
            "clientDataJSON": b64(client_data),
            "signature": b64(&a.signature),
            "userHandle": a.user_handle.as_deref().map(b64),
        },
        "type": "public-key",
    })
    .to_string()
}

#[derive(Clone, Debug, PartialEq)]
pub enum Cbor {
    Uint(u64),
    Neg(u64),
    Bytes(Vec<u8>),
    Text(String),
    Array(Vec<Cbor>),
    Map(Vec<(Cbor, Cbor)>),
    Bool(bool),
    Null,
}

fn head(out: &mut Vec<u8>, major: u8, n: u64) {
    let m = major << 5;
    match n {
        0..=23 => out.push(m | n as u8),
        24..=0xff => out.extend([m | 24, n as u8]),
        0x100..=0xffff => {
            out.push(m | 25);
            out.extend((n as u16).to_be_bytes());
        }
        0x1_0000..=0xffff_ffff => {
            out.push(m | 26);
            out.extend((n as u32).to_be_bytes());
        }
        _ => {
            out.push(m | 27);
            out.extend(n.to_be_bytes());
        }
    }
}

pub fn encode(v: &Cbor, out: &mut Vec<u8>) {
    match v {
        Cbor::Uint(n) => head(out, 0, *n),
        Cbor::Neg(n) => head(out, 1, *n),
        Cbor::Bytes(b) => {
            head(out, 2, b.len() as u64);
            out.extend(b);
        }
        Cbor::Text(t) => {
            head(out, 3, t.len() as u64);
            out.extend(t.as_bytes());
        }
        Cbor::Array(a) => {
            head(out, 4, a.len() as u64);
            for x in a {
                encode(x, out);
            }
        }
        Cbor::Map(m) => {
            head(out, 5, m.len() as u64);
            for (k, x) in m {
                encode(k, out);
                encode(x, out);
            }
        }
        Cbor::Bool(b) => out.push(if *b { 0xf5 } else { 0xf4 }),
        Cbor::Null => out.push(0xf6),
    }
}

pub fn decode(data: &[u8]) -> Result<(Cbor, usize), FidoError> {
    let bad = || FidoError::Protocol("bad CBOR".into());
    let first = *data.first().ok_or_else(bad)?;
    let (major, info) = (first >> 5, first & 0x1f);
    let (n, mut pos) = match info {
        0..=23 => (u64::from(info), 1),
        24 => (u64::from(*data.get(1).ok_or_else(bad)?), 2),
        25 => (u64::from(u16::from_be_bytes(data.get(1..3).ok_or_else(bad)?.try_into().map_err(|_| bad())?)), 3),
        26 => (u64::from(u32::from_be_bytes(data.get(1..5).ok_or_else(bad)?.try_into().map_err(|_| bad())?)), 5),
        27 => (u64::from_be_bytes(data.get(1..9).ok_or_else(bad)?.try_into().map_err(|_| bad())?), 9),
        _ => return Err(bad()),
    };
    let take = |pos: usize, n: u64| -> Result<&[u8], FidoError> { data.get(pos..pos + n as usize).ok_or_else(bad) };
    let v = match major {
        0 => Cbor::Uint(n),
        1 => Cbor::Neg(n),
        2 => {
            let b = take(pos, n)?.to_vec();
            pos += n as usize;
            Cbor::Bytes(b)
        }
        3 => {
            let t = String::from_utf8_lossy(take(pos, n)?).into_owned();
            pos += n as usize;
            Cbor::Text(t)
        }
        4 => {
            let mut a = Vec::new();
            for _ in 0..n {
                let (x, used) = decode(data.get(pos..).ok_or_else(bad)?)?;
                pos += used;
                a.push(x);
            }
            Cbor::Array(a)
        }
        5 => {
            let mut m = Vec::new();
            for _ in 0..n {
                let (k, used) = decode(data.get(pos..).ok_or_else(bad)?)?;
                pos += used;
                let (x, used) = decode(data.get(pos..).ok_or_else(bad)?)?;
                pos += used;
                m.push((k, x));
            }
            Cbor::Map(m)
        }
        6 => {
            let (x, used) = decode(data.get(pos..).ok_or_else(bad)?)?;
            pos += used;
            x
        }
        7 => match info {
            20 => Cbor::Bool(false),
            21 => Cbor::Bool(true),
            22 | 23 => Cbor::Null,
            _ => return Err(bad()),
        },
        _ => return Err(bad()),
    };
    Ok((v, pos))
}

fn text(s: &str) -> Cbor {
    Cbor::Text(s.to_owned())
}

pub const CMD_GET_ASSERTION: u8 = 0x02;

pub fn get_assertion_request(req: &Request, client_data_hash: &[u8]) -> Vec<u8> {
    let mut m = vec![(Cbor::Uint(1), text(&req.rp_id)), (Cbor::Uint(2), Cbor::Bytes(client_data_hash.to_vec()))];
    if !req.allow.is_empty() {
        m.push((
            Cbor::Uint(3),
            Cbor::Array(req.allow.iter().map(|id| Cbor::Map(vec![(text("id"), Cbor::Bytes(id.clone())), (text("type"), text("public-key"))])).collect()),
        ));
    }
    m.push((Cbor::Uint(5), Cbor::Map(vec![(text("up"), Cbor::Bool(true))])));
    let mut out = vec![CMD_GET_ASSERTION];
    encode(&Cbor::Map(m), &mut out);
    out
}

pub fn status_error(status: u8) -> FidoError {
    match status {
        0x2e => FidoError::NoCredential,
        0x31 | 0x35 | 0x36 => FidoError::PinRequired,
        0x27 | 0x2d => FidoError::Cancelled,
        0x2f => FidoError::Timeout,
        s => FidoError::Device(s),
    }
}

pub fn parse_assertion(resp: &[u8], req: &Request) -> Result<Assertion, FidoError> {
    let (&status, body) = resp.split_first().ok_or_else(|| FidoError::Protocol("empty response".into()))?;
    if status != 0 {
        return Err(status_error(status));
    }
    let (Cbor::Map(m), _) = decode(body)? else { return Err(FidoError::Protocol("response is not a map".into())) };
    let fields: BTreeMap<u64, Cbor> = m.into_iter().filter_map(|(k, v)| if let Cbor::Uint(k) = k { Some((k, v)) } else { None }).collect();
    let bytes_in = |v: Option<&Cbor>, key: &str| -> Option<Vec<u8>> {
        match v? {
            Cbor::Map(m) => m.iter().find_map(|(k, v)| match (k, v) {
                (Cbor::Text(k), Cbor::Bytes(b)) if k == key => Some(b.clone()),
                _ => None,
            }),
            _ => None,
        }
    };
    let credential_id = bytes_in(fields.get(&1), "id").or_else(|| (req.allow.len() == 1).then(|| req.allow[0].clone())).ok_or_else(|| FidoError::Protocol("missing credential".into()))?;
    let Some(Cbor::Bytes(auth_data)) = fields.get(&2).cloned() else { return Err(FidoError::Protocol("missing authenticator data".into())) };
    let Some(Cbor::Bytes(signature)) = fields.get(&3).cloned() else { return Err(FidoError::Protocol("missing signature".into())) };
    Ok(Assertion { credential_id, auth_data, signature, user_handle: bytes_in(fields.get(&4), "id") })
}

pub const HID_REPORT: usize = 64;
pub const CTAPHID_INIT: u8 = 0x86;
pub const CTAPHID_CBOR: u8 = 0x90;
pub const CTAPHID_CANCEL: u8 = 0x91;
pub const CTAPHID_KEEPALIVE: u8 = 0xbb;
pub const CTAPHID_ERROR: u8 = 0xbf;
pub const BROADCAST: [u8; 4] = [0xff; 4];

pub fn frames(cid: [u8; 4], cmd: u8, data: &[u8]) -> Vec<[u8; HID_REPORT]> {
    let mut out = Vec::new();
    let mut first = [0u8; HID_REPORT];
    first[..4].copy_from_slice(&cid);
    first[4] = cmd;
    first[5..7].copy_from_slice(&(data.len() as u16).to_be_bytes());
    let n = data.len().min(HID_REPORT - 7);
    first[7..7 + n].copy_from_slice(&data[..n]);
    out.push(first);
    for (seq, chunk) in data[n..].chunks(HID_REPORT - 5).enumerate() {
        let mut f = [0u8; HID_REPORT];
        f[..4].copy_from_slice(&cid);
        f[4] = seq as u8;
        f[5..5 + chunk.len()].copy_from_slice(chunk);
        out.push(f);
    }
    out
}

#[derive(Default)]
pub struct Reassembly {
    cmd: u8,
    total: usize,
    data: Vec<u8>,
    next_seq: u8,
}

pub enum Frame {
    Pending,
    KeepAlive,
    Done(u8, Vec<u8>),
}

impl Reassembly {
    pub fn push(&mut self, cid: [u8; 4], f: &[u8]) -> Result<Frame, FidoError> {
        if f.len() < 5 || f[..4] != cid {
            return Ok(Frame::Pending);
        }
        if f[4] & 0x80 != 0 {
            if f[4] == CTAPHID_KEEPALIVE {
                return Ok(Frame::KeepAlive);
            }
            let total = usize::from(u16::from_be_bytes([f[5], f[6]]));
            self.cmd = f[4];
            self.total = total;
            self.next_seq = 0;
            self.data = f[7..].iter().copied().take(total).collect();
        } else {
            if f[4] != self.next_seq {
                return Err(FidoError::Protocol("frame out of order".into()));
            }
            self.next_seq += 1;
            let left = self.total.saturating_sub(self.data.len());
            self.data.extend(f[5..].iter().copied().take(left));
        }
        if self.data.len() >= self.total {
            if self.cmd == CTAPHID_ERROR {
                return Err(FidoError::Device(self.data.first().copied().unwrap_or(0)));
            }
            return Ok(Frame::Done(self.cmd, std::mem::take(&mut self.data)));
        }
        Ok(Frame::Pending)
    }
}

pub fn is_fido_descriptor(desc: &[u8]) -> bool {
    desc.windows(3).any(|w| w == [0x06, 0xd0, 0xf1])
}

#[cfg(target_os = "linux")]
mod hid {
    use std::io::{Read, Write};
    use std::os::unix::fs::OpenOptionsExt;

    use super::*;

    const O_NONBLOCK: i32 = 0o4000;

    pub fn devices() -> Vec<std::path::PathBuf> {
        let Ok(dir) = std::fs::read_dir("/sys/class/hidraw") else { return Vec::new() };
        let mut out: Vec<_> = dir
            .flatten()
            .filter(|e| std::fs::read(e.path().join("device/report_descriptor")).is_ok_and(|d| is_fido_descriptor(&d)))
            .map(|e| std::path::Path::new("/dev").join(e.file_name()))
            .collect();
        out.sort();
        out
    }

    pub struct Device {
        file: std::fs::File,
        cid: [u8; 4],
    }

    impl Device {
        pub fn open(path: &std::path::Path) -> Result<Self, FidoError> {
            let file = std::fs::OpenOptions::new().read(true).write(true).custom_flags(O_NONBLOCK).open(path).map_err(|e| FidoError::Io(e.to_string()))?;
            let mut d = Self { file, cid: BROADCAST };
            let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
            let nonce: [u8; 8] = seed.to_le_bytes();
            let (_, resp) = d.call(CTAPHID_INIT, &nonce, Instant::now() + Duration::from_secs(3))?;
            if resp.len() < 12 || resp[..8] != nonce {
                return Err(FidoError::Protocol("bad INIT reply".into()));
            }
            d.cid.copy_from_slice(&resp[8..12]);
            Ok(d)
        }

        fn write(&mut self, f: &[u8; HID_REPORT]) -> Result<(), FidoError> {
            let mut report = [0u8; HID_REPORT + 1];
            report[1..].copy_from_slice(f);
            self.file.write_all(&report).map_err(|e| FidoError::Io(e.to_string()))
        }

        pub fn call(&mut self, cmd: u8, data: &[u8], deadline: Instant) -> Result<(u8, Vec<u8>), FidoError> {
            for f in frames(self.cid, cmd, data) {
                self.write(&f)?;
            }
            let mut r = Reassembly::default();
            let mut buf = [0u8; HID_REPORT];
            loop {
                if Instant::now() > deadline {
                    let _ = self.write(&frames(self.cid, CTAPHID_CANCEL, &[])[0]);
                    return Err(FidoError::Timeout);
                }
                if super::cancelled() {
                    let _ = self.write(&frames(self.cid, CTAPHID_CANCEL, &[])[0]);
                    return Err(FidoError::Cancelled);
                }
                match self.file.read(&mut buf) {
                    Ok(n) if n > 0 => match r.push(self.cid, &buf[..n])? {
                        Frame::Done(c, d) => return Ok((c, d)),
                        Frame::KeepAlive | Frame::Pending => {}
                    },
                    Ok(_) => std::thread::sleep(Duration::from_millis(10)),
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(10)),
                    Err(e) => return Err(FidoError::Io(e.to_string())),
                }
            }
        }
    }
}

static CANCEL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn cancel() {
    CANCEL.store(true, std::sync::atomic::Ordering::Relaxed);
}

fn cancelled() -> bool {
    CANCEL.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn has_device() -> bool {
    #[cfg(target_os = "linux")]
    {
        !hid::devices().is_empty()
    }
    #[cfg(not(target_os = "linux"))]
    {
        false
    }
}

pub fn get_assertion(options: &str) -> Result<String, FidoError> {
    let req = parse_request(options)?;
    let cd = client_data(&req.challenge, ORIGIN);
    let hash = Sha256::digest(&cd);
    let body = get_assertion_request(&req, &hash);
    let deadline = Instant::now() + req.timeout.unwrap_or(DEFAULT_TIMEOUT).min(Duration::from_secs(120));
    CANCEL.store(false, std::sync::atomic::Ordering::Relaxed);
    #[cfg(target_os = "linux")]
    {
        let paths = hid::devices();
        if paths.is_empty() {
            return Err(FidoError::NoDevice);
        }
        let mut last = FidoError::NoDevice;
        for p in paths {
            match hid::Device::open(&p).and_then(|mut d| d.call(CTAPHID_CBOR, &body, deadline)) {
                Ok((_, resp)) => match parse_assertion(&resp, &req) {
                    Ok(a) => return Ok(credential_json(&a, &cd)),
                    Err(e) => last = e,
                },
                Err(e) => last = e,
            }
        }
        Err(last)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (body, deadline);
        Err(FidoError::Unsupported)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OPTS: &str = r#"{"publicKey":{"challenge":"q83vEjRWeJA","timeout":60000,"rpId":"discord.com","allowCredentials":[{"type":"public-key","id":"AQID"}],"userVerification":"discouraged"}}"#;

    #[test]
    fn request_options_come_from_the_login_payload() {
        let r = parse_request(OPTS).unwrap();
        assert_eq!(r.rp_id, "discord.com");
        assert_eq!(r.allow, vec![vec![1, 2, 3]]);
        assert_eq!(r.user_verification, "discouraged");
        assert_eq!(r.timeout, Some(Duration::from_secs(60)));
        let cd = String::from_utf8(client_data(&r.challenge, ORIGIN)).unwrap();
        assert_eq!(cd, r#"{"type":"webauthn.get","challenge":"q83vEjRWeJA","origin":"https://discord.com","crossOrigin":false}"#);
    }

    #[test]
    fn cbor_round_trips_the_get_assertion_shapes() {
        let v = Cbor::Map(vec![
            (Cbor::Uint(1), text("discord.com")),
            (Cbor::Uint(2), Cbor::Bytes(vec![7; 32])),
            (Cbor::Uint(3), Cbor::Array(vec![Cbor::Map(vec![(text("id"), Cbor::Bytes(vec![1, 2, 3])), (text("type"), text("public-key"))])])),
            (Cbor::Uint(5), Cbor::Map(vec![(text("up"), Cbor::Bool(true))])),
            (Cbor::Uint(300), Cbor::Neg(7)),
        ]);
        let mut out = Vec::new();
        encode(&v, &mut out);
        assert_eq!(&out[..3], &[0xa5, 0x01, 0x6b]);
        let (back, used) = decode(&out).unwrap();
        assert_eq!((back, used), (v, out.len()));
        let req = parse_request(OPTS).unwrap();
        let body = get_assertion_request(&req, &[0; 32]);
        assert_eq!(body[0], CMD_GET_ASSERTION);
        assert!(decode(&body[1..]).is_ok());
    }

    #[test]
    fn assertion_reply_becomes_the_client_credential_json() {
        let req = parse_request(OPTS).unwrap();
        let mut resp = vec![0];
        encode(
            &Cbor::Map(vec![
                (Cbor::Uint(1), Cbor::Map(vec![(text("id"), Cbor::Bytes(vec![1, 2, 3])), (text("type"), text("public-key"))])),
                (Cbor::Uint(2), Cbor::Bytes(vec![9; 37])),
                (Cbor::Uint(3), Cbor::Bytes(vec![4, 5])),
            ]),
            &mut resp,
        );
        let a = parse_assertion(&resp, &req).unwrap();
        assert_eq!(a.credential_id, vec![1, 2, 3]);
        let j: Value = serde_json::from_str(&credential_json(&a, b"{}")).unwrap();
        assert_eq!(j["id"], "AQID");
        assert_eq!(j["rawId"], "AQID");
        assert_eq!(j["type"], "public-key");
        assert_eq!(j["response"]["signature"], "BAU");
        assert_eq!(j["response"]["clientDataJSON"], "e30");
        assert!(j["response"]["userHandle"].is_null());
        assert_eq!(parse_assertion(&[0x2e], &req), Err(FidoError::NoCredential));
        assert_eq!(parse_assertion(&[0x36], &req), Err(FidoError::PinRequired));
    }

    #[test]
    fn hid_frames_split_and_join_long_messages() {
        let data: Vec<u8> = (0..200u32).map(|i| i as u8).collect();
        let cid = [1, 2, 3, 4];
        let fs = frames(cid, CTAPHID_CBOR, &data);
        assert_eq!(fs.len(), 4);
        assert_eq!(fs[0][4], CTAPHID_CBOR);
        assert_eq!(&fs[0][5..7], &[0, 200]);
        assert_eq!(fs[1][4], 0);
        let mut r = Reassembly::default();
        let mut ka = [0u8; HID_REPORT];
        ka[..4].copy_from_slice(&cid);
        ka[4] = CTAPHID_KEEPALIVE;
        assert!(matches!(r.push(cid, &ka), Ok(Frame::KeepAlive)));
        let mut done = None;
        for f in &fs {
            if let Frame::Done(c, d) = r.push(cid, f).unwrap() {
                done = Some((c, d));
            }
        }
        assert_eq!(done, Some((CTAPHID_CBOR, data)));
    }

    #[test]
    fn fido_usage_page_is_found_in_the_report_descriptor() {
        assert!(is_fido_descriptor(&[0x06, 0xd0, 0xf1, 0x09, 0x01, 0xa1, 0x01]));
        assert!(!is_fido_descriptor(&[0x05, 0x01, 0x09, 0x06]));
    }
}
