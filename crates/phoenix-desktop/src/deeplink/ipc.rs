#[cfg(unix)]
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::time::Duration;

use futures::channel::mpsc::UnboundedSender;

use super::Message;

const TIMEOUT: Duration = Duration::from_secs(2);
const MAX_LINE: u64 = 8192;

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

#[cfg(unix)]
fn read_message(stream: impl std::io::Read) -> Option<Message> {
    let mut line = String::new();
    BufReader::new(std::io::Read::take(stream, MAX_LINE)).read_line(&mut line).ok()?;
    Message::decode(&line)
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
    endpoint().is_some_and(|path| tcp::forward(&path, msg))
}

#[cfg(not(unix))]
pub fn listen(tx: UnboundedSender<Message>) -> bool {
    endpoint().is_some_and(|path| tcp::listen(&path, tx))
}

#[cfg(any(not(unix), test))]
mod tcp {
    use std::io::{Read, Write};
    use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
    use std::path::Path;
    use std::time::Instant;

    use super::{MAX_LINE, Message, TIMEOUT, UnboundedSender};

    const GREETING: &str = "phoenix-instance 1\n";
    const ACK: &str = "ok\n";

    fn read_line(stream: &mut TcpStream, max: u64) -> Option<String> {
        let deadline = Instant::now() + TIMEOUT;
        let mut line = Vec::new();
        let mut chunk = [0; 512];
        while !line.ends_with(b"\n") {
            let left = deadline.checked_duration_since(Instant::now()).filter(|d| !d.is_zero())?;
            stream.set_read_timeout(Some(left)).ok()?;
            let n = stream.read(&mut chunk).ok()?;
            if n == 0 || (line.len() + n) as u64 > max {
                return None;
            }
            line.extend_from_slice(&chunk[..n]);
        }
        String::from_utf8(line).ok()
    }

    pub fn forward(path: &Path, msg: &Message) -> bool {
        let Some(port) = std::fs::read_to_string(path).ok().and_then(|s| s.trim().parse::<u16>().ok()) else { return false };
        let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
        let Ok(mut s) = TcpStream::connect_timeout(&addr, TIMEOUT) else { return false };
        let _ = s.set_write_timeout(Some(TIMEOUT));
        if read_line(&mut s, GREETING.len() as u64).as_deref() != Some(GREETING) {
            return false;
        }
        s.write_all(msg.encode().as_bytes()).is_ok() && read_line(&mut s, ACK.len() as u64).as_deref() == Some(ACK)
    }

    pub fn listen(path: &Path, tx: UnboundedSender<Message>) -> bool {
        let Ok(listener) = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)) else { return false };
        let Ok(port) = listener.local_addr().map(|a| a.port()) else { return false };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if std::fs::write(path, port.to_string()).is_err() {
            return false;
        }
        std::thread::Builder::new()
            .name("phoenix-instance".into())
            .spawn(move || {
                for mut stream in listener.incoming().flatten() {
                    let _ = stream.set_write_timeout(Some(TIMEOUT));
                    if stream.write_all(GREETING.as_bytes()).is_err() {
                        continue;
                    }
                    if let Some(m) = read_line(&mut stream, MAX_LINE).and_then(|l| Message::decode(&l)) {
                        if tx.unbounded_send(m).is_err() {
                            break;
                        }
                        let _ = stream.write_all(ACK.as_bytes());
                    }
                }
            })
            .is_ok()
    }

    #[cfg(test)]
    mod tests {
        use std::path::PathBuf;
        use std::thread::JoinHandle;

        use super::*;

        fn port_file(name: &str) -> PathBuf {
            let dir = std::env::temp_dir().join(format!("phoenix-ipc-tcp-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            dir.join("instance.port")
        }

        fn stranger(path: &Path, says: &'static str) -> JoinHandle<Vec<u8>> {
            let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
            std::fs::write(path, listener.local_addr().unwrap().port().to_string()).unwrap();
            std::thread::spawn(move || {
                let (mut s, _) = listener.accept().unwrap();
                s.write_all(says.as_bytes()).unwrap();
                let mut got = Vec::new();
                let _ = s.read_to_end(&mut got);
                got
            })
        }

        fn link() -> Message {
            Message { token: Some("tok".into()), url: Some("discord://-/invite/abc".into()) }
        }

        #[test]
        fn a_stale_port_held_by_a_silent_program_receives_nothing() {
            let path = port_file("silent");
            let server = stranger(&path, "");
            let start = Instant::now();
            assert!(!forward(&path, &link()));
            assert!(start.elapsed() < TIMEOUT * 3);
            assert!(server.join().unwrap().is_empty());
        }

        #[test]
        fn a_stale_port_answering_something_else_receives_nothing() {
            let path = port_file("garbage");
            let server = stranger(&path, "HTTP/1.1 400 Bad Request\r\n\r\n");
            assert!(!forward(&path, &link()));
            assert!(server.join().unwrap().is_empty());
        }

        #[test]
        fn a_greeting_without_an_acknowledgement_is_not_a_success() {
            let path = port_file("noack");
            let server = stranger(&path, GREETING);
            assert!(!forward(&path, &link()));
            assert_eq!(server.join().unwrap(), link().encode().into_bytes());
        }

        #[test]
        fn the_listening_instance_takes_over_the_port_and_acknowledges() {
            let path = port_file("live");
            std::fs::write(&path, "1").unwrap();
            let (tx, rx) = super::super::super::channel();
            assert!(listen(&path, tx));
            assert!(forward(&path, &link()));
            let got = futures::executor::block_on(futures::StreamExt::into_future(rx)).0;
            assert_eq!(got, Some(link()));
        }
    }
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
