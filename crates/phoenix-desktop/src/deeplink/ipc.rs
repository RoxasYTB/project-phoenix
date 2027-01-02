use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::time::Duration;

use futures::channel::mpsc::UnboundedSender;

use super::Message;

const TIMEOUT: Duration = Duration::from_secs(2);
const MAX_LINE: u64 = 8192;
#[cfg(windows)]
const HANDOVER: Duration = Duration::from_secs(10);

const MAX_SOCKET_PATH: usize = 100;

#[cfg(test)]
thread_local! {
    static TEST_ENDPOINT: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

pub fn endpoint() -> Option<PathBuf> {
    #[cfg(test)]
    if let Some(p) = TEST_ENDPOINT.with(|e| e.borrow().clone()) {
        return Some(p);
    }
    let dir = phoenix_base::paths::config_dir()?;
    let path = dir.join(if cfg!(unix) { "instance.sock" } else { "instance.port" });
    if !cfg!(unix) || path.as_os_str().len() < MAX_SOCKET_PATH {
        return Some(path);
    }
    Some(std::env::temp_dir().join(format!("discord-phoenix-{:016x}.sock", fnv(path.as_os_str().as_encoded_bytes()))))
}

pub fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3))
}

fn read_message(stream: impl std::io::Read) -> Option<Message> {
    let mut line = String::new();
    BufReader::new(std::io::Read::take(stream, MAX_LINE)).read_line(&mut line).ok()?;
    Message::decode(&line)
}

#[cfg(not(windows))]
pub fn start_or_forward(msg: &Message, restarted: bool) -> bool {
    restarted || !forward(msg)
}

#[cfg(windows)]
pub fn start_or_forward(msg: &Message, restarted: bool) -> bool {
    let Some(path) = endpoint() else { return true };
    let name = format!("Local\\discord-phoenix-{:016x}", fnv(path.as_os_str().to_string_lossy().to_lowercase().as_bytes()));
    if claim(&name, if restarted { HANDOVER } else { Duration::ZERO }) {
        let _ = std::fs::remove_file(&path);
        return true;
    }
    if restarted {
        return true;
    }
    let deadline = std::time::Instant::now() + HANDOVER;
    while !forward(msg) {
        if claim(&name, Duration::from_millis(100)) {
            return true;
        }
        if std::time::Instant::now() >= deadline {
            tracing::warn!("the running instance did not answer");
            return false;
        }
    }
    false
}

#[cfg(windows)]
fn claim(name: &str, wait: Duration) -> bool {
    use windows::Win32::Foundation::{CloseHandle, WAIT_ABANDONED, WAIT_OBJECT_0};
    use windows::Win32::System::Threading::{CreateMutexW, WaitForSingleObject};
    // SAFETY: the name is a valid wide string for the call, and the handle is either closed here or kept open until the process exits.
    unsafe {
        let Ok(mutex) = CreateMutexW(None, false, &windows::core::HSTRING::from(name)) else { return true };
        let state = WaitForSingleObject(mutex, wait.as_millis() as u32);
        if state == WAIT_OBJECT_0 || state == WAIT_ABANDONED {
            return true;
        }
        let _ = CloseHandle(mutex);
    }
    false
}

#[cfg(windows)]
fn allow_focus() {
    use windows::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};
    // SAFETY: the call only takes an integer and passes no memory.
    let _ = unsafe { AllowSetForegroundWindow(ASFW_ANY) };
}

#[cfg(unix)]
pub fn forward(msg: &Message) -> bool {
    use std::os::unix::net::UnixStream;
    let Some(path) = endpoint() else { return false };
    let Ok(mut s) = UnixStream::connect(&path) else { return false };
    let _ = s.set_write_timeout(Some(TIMEOUT));
    s.write_all(msg.encode().as_bytes()).and_then(|_| s.flush()).is_ok()
}

#[cfg(unix)]
pub fn listen(tx: UnboundedSender<Message>) -> bool {
    use std::os::unix::net::{UnixListener, UnixStream};
    let Some(path) = endpoint() else { return false };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if path.exists() && UnixStream::connect(&path).is_err() {
        let _ = std::fs::remove_file(&path);
    }
    let listener = match UnixListener::bind(&path) {
        Ok(l) => l,
        Err(e) => {
            tracing::warn!("instance socket unavailable: {e}");
            return false;
        }
    };
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    std::thread::Builder::new()
        .name("phoenix-instance".into())
        .spawn(move || {
            for stream in listener.incoming().flatten() {
                let _ = stream.set_read_timeout(Some(TIMEOUT));
                if let Some(m) = read_message(&stream)
                    && tx.unbounded_send(m).is_err()
                {
                    break;
                }
            }
        })
        .is_ok()
}

#[cfg(not(unix))]
pub fn forward(msg: &Message) -> bool {
    use std::net::{Ipv4Addr, SocketAddr, TcpStream};
    let Some(path) = endpoint() else { return false };
    let Some(port) = std::fs::read_to_string(&path).ok().and_then(|s| s.trim().parse::<u16>().ok()) else { return false };
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let Ok(mut s) = TcpStream::connect_timeout(&addr, TIMEOUT) else { return false };
    #[cfg(windows)]
    allow_focus();
    let _ = s.set_write_timeout(Some(TIMEOUT));
    s.write_all(msg.encode().as_bytes()).and_then(|_| s.flush()).is_ok()
}

#[cfg(not(unix))]
pub fn listen(tx: UnboundedSender<Message>) -> bool {
    use std::net::{Ipv4Addr, TcpListener};
    let Some(path) = endpoint() else { return false };
    let Ok(listener) = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)) else { return false };
    let Ok(port) = listener.local_addr().map(|a| a.port()) else { return false };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if std::fs::write(&path, port.to_string()).is_err() {
        return false;
    }
    std::thread::Builder::new()
        .name("phoenix-instance".into())
        .spawn(move || {
            for stream in listener.incoming().flatten() {
                let _ = stream.set_read_timeout(Some(TIMEOUT));
                if let Some(m) = read_message(&stream)
                    && tx.unbounded_send(m).is_err()
                {
                    break;
                }
            }
        })
        .is_ok()
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn long_profile_paths_get_a_short_stable_socket() {
        assert_eq!(fnv(b"a"), fnv(b"a"));
        assert_ne!(fnv(b"a"), fnv(b"b"));
        assert!(endpoint().is_some_and(|p| p.as_os_str().len() < MAX_SOCKET_PATH + 40));
    }

    #[test]
    fn a_second_launch_reaches_the_listening_instance() {
        let dir = std::env::temp_dir().join(format!("phoenix-ipc-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        TEST_ENDPOINT.with(|e| *e.borrow_mut() = Some(dir.join("instance.sock")));
        let (tx, rx) = super::super::channel();
        assert!(!forward(&Message::default()));
        assert!(listen(tx));
        let msg = Message { token: None, url: Some("discord://-/channels/1/2".into()) };
        assert!(forward(&msg));
        let got = futures::executor::block_on(futures::StreamExt::into_future(rx)).0;
        assert_eq!(got, Some(msg));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(all(test, windows))]
mod windows_tests {
    use super::*;

    #[test]
    fn only_one_launch_starts_and_the_others_reach_it() {
        let dir = std::env::temp_dir().join(format!("phoenix-ipc-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let port = dir.join("instance.port");
        let use_endpoint = |p: PathBuf| TEST_ENDPOINT.with(|e| *e.borrow_mut() = Some(p));
        use_endpoint(port.clone());
        assert!(start_or_forward(&Message::default(), false));
        let (tx, rx) = super::super::channel();
        let msg = Message { token: None, url: Some("discord://-/channels/1/2".into()) };
        let (path, sent) = (port.clone(), msg.clone());
        let second = std::thread::spawn(move || {
            TEST_ENDPOINT.with(|e| *e.borrow_mut() = Some(path));
            start_or_forward(&sent, false)
        });
        std::thread::sleep(Duration::from_millis(300));
        assert!(!second.is_finished());
        assert!(listen(tx));
        assert!(!second.join().unwrap());
        let got = futures::executor::block_on(futures::StreamExt::into_future(rx)).0;
        assert_eq!(got, Some(msg));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_closed_instance_releases_the_claim() {
        let name = format!("Local\\phoenix-claim-test-{}", std::process::id());
        let first = name.clone();
        assert!(std::thread::spawn(move || claim(&first, Duration::ZERO)).join().unwrap());
        assert!(claim(&name, Duration::ZERO));
        let other = name.clone();
        assert!(!std::thread::spawn(move || claim(&other, Duration::ZERO)).join().unwrap());
    }
}
