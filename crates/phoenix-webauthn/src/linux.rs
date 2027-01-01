use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read as _, Write as _},
    os::unix::fs::OpenOptionsExt as _,
    path::Path,
    time::{Duration, Instant},
};

use crate::{Devices, PACKET, Transport};

const FIDO_USAGE_PAGE: u32 = 0xf1d0;
const O_NONBLOCK: i32 = 0o4000;
const POLL: Duration = Duration::from_millis(5);

struct Hidraw(File);

impl Transport for Hidraw {
    fn write(&mut self, packet: &[u8; PACKET]) -> io::Result<()> {
        let mut report = [0; PACKET + 1];
        report[1..].copy_from_slice(packet);
        match self.0.write(&report)? {
            n if n == report.len() => Ok(()),
            _ => Err(io::ErrorKind::WriteZero.into()),
        }
    }

    fn read(&mut self, timeout: Duration) -> io::Result<Option<[u8; PACKET]>> {
        let deadline = Instant::now() + timeout;
        let mut packet = [0; PACKET];
        loop {
            match self.0.read(&mut packet) {
                Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
                Ok(_) => return Ok(Some(packet)),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
            if Instant::now() >= deadline {
                return Ok(None);
            }
            std::thread::sleep(POLL);
        }
    }
}

fn is_fido(descriptor: &[u8]) -> bool {
    let mut at = 0;
    while let Some(&prefix) = descriptor.get(at) {
        if prefix == 0xfe {
            at += 3 + descriptor.get(at + 1).map_or(0, |&n| usize::from(n));
            continue;
        }
        let size = [0, 1, 2, 4][usize::from(prefix & 3)];
        let Some(data) = descriptor.get(at + 1..at + 1 + size) else { break };
        if prefix & 0xfc == 0x04 && data.iter().rev().fold(0, |v, &b| (v << 8) | u32::from(b)) == FIDO_USAGE_PAGE {
            return true;
        }
        at += 1 + size;
    }
    false
}

fn fido_nodes(class: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(class) else { return Vec::new() };
    let mut nodes: Vec<String> = entries
        .filter_map(|e| {
            let name = e.ok()?.file_name().into_string().ok()?;
            let descriptor = fs::read(class.join(&name).join("device/report_descriptor")).ok()?;
            is_fido(&descriptor).then_some(name)
        })
        .collect();
    nodes.sort();
    nodes
}

pub(crate) fn discover() -> Devices {
    let mut devices = Devices { transports: Vec::new(), denied: false };
    for name in fido_nodes(Path::new("/sys/class/hidraw")) {
        match OpenOptions::new().read(true).write(true).custom_flags(O_NONBLOCK).open(Path::new("/dev").join(name)) {
            Ok(file) => devices.transports.push(Box::new(Hidraw(file))),
            Err(e) if e.kind() == io::ErrorKind::PermissionDenied => devices.denied = true,
            Err(_) => {}
        }
    }
    devices
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &[u8] = &[0x06, 0xd0, 0xf1, 0x09, 0x01, 0xa1, 0x01, 0xc0];
    const KEYBOARD: &[u8] = &[0x05, 0x01, 0x09, 0x06, 0xa1, 0x01, 0xc0];

    #[test]
    fn only_the_fido_usage_page_is_a_security_key() {
        assert!(is_fido(KEY));
        assert!(!is_fido(KEYBOARD));
        assert!(!is_fido(&[0x06, 0xd0]));
        assert!(!is_fido(&[0x26, 0xd0, 0xf1]));
    }

    #[test]
    fn nodes_are_picked_from_their_report_descriptor() {
        let root = std::env::temp_dir().join(format!("phoenix-hidraw-{}", std::process::id()));
        for (name, descriptor) in [("hidraw0", KEYBOARD), ("hidraw1", KEY)] {
            let dir = root.join(name).join("device");
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("report_descriptor"), descriptor).unwrap();
        }
        assert_eq!(fido_nodes(&root), ["hidraw1"]);
        fs::remove_dir_all(root).unwrap();
    }
}
