use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex, PoisonError};

use crate::host::{FromHost, ToHost};

pub struct Window {
    child: Child,
    stdin: Arc<Mutex<Option<ChildStdin>>>,
}

impl Window {
    pub fn spawn(exe: &Path, open: &ToHost, on: impl Fn(FromHost) + Send + 'static) -> std::io::Result<Self> {
        let mut child = Command::new(exe)
            .arg(crate::HOST_FLAG)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let stdout = child.stdout.take().ok_or_else(|| std::io::Error::other("activity host stdout"))?;
        let stdin = Arc::new(Mutex::new(child.stdin.take()));
        std::thread::Builder::new().name("phoenix-activity-host".into()).spawn(move || {
            let mut closed = false;
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                if let Some(m) = FromHost::decode(&line) {
                    closed |= matches!(m, FromHost::Closed | FromHost::Failed(_));
                    on(m);
                }
            }
            if !closed {
                on(FromHost::Closed);
            }
        })?;
        let w = Self { child, stdin };
        w.send(open);
        Ok(w)
    }

    pub fn send(&self, m: &ToHost) -> bool {
        let mut guard = self.stdin.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(stdin) = guard.as_mut() else { return false };
        let ok = writeln!(stdin, "{}", m.encode()).and_then(|_| stdin.flush()).is_ok();
        if !ok {
            *guard = None;
        }
        ok
    }

    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    pub fn running(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        self.send(&ToHost::Close);
        self.stdin.lock().unwrap_or_else(PoisonError::into_inner).take();
        for _ in 0..20 {
            if !self.running() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
