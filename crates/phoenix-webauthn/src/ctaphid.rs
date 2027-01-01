use std::{
    io,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

use crate::Error;

pub const PACKET: usize = 64;

const BROADCAST: [u8; 4] = [0xff; 4];
pub(crate) const MSG: u8 = 0x83;
pub(crate) const INIT: u8 = 0x86;
pub(crate) const CBOR: u8 = 0x90;
pub(crate) const CANCEL: u8 = 0x91;
pub(crate) const KEEPALIVE: u8 = 0xbb;
pub(crate) const ERROR: u8 = 0xbf;
const CAPABILITY_CBOR: u8 = 0x04;
const MAX_MESSAGE: usize = 57 + 128 * 59;
const POLL: Duration = Duration::from_millis(50);
const INIT_TIMEOUT: Duration = Duration::from_secs(2);
const CANCEL_GRACE: Duration = Duration::from_secs(1);

pub trait Transport: Send {
    fn write(&mut self, packet: &[u8; PACKET]) -> io::Result<()>;
    fn read(&mut self, timeout: Duration) -> io::Result<Option<[u8; PACKET]>>;
}

pub(crate) fn packets(cid: [u8; 4], command: u8, data: &[u8]) -> Vec<[u8; PACKET]> {
    let mut first = [0; PACKET];
    first[..4].copy_from_slice(&cid);
    first[4] = command;
    first[5..7].copy_from_slice(&(data.len() as u16).to_be_bytes());
    let head = data.len().min(PACKET - 7);
    first[7..7 + head].copy_from_slice(&data[..head]);
    let rest = data[head..].chunks(PACKET - 5).enumerate().map(|(seq, chunk)| {
        let mut p = [0; PACKET];
        p[..4].copy_from_slice(&cid);
        p[4] = seq as u8;
        p[5..5 + chunk.len()].copy_from_slice(chunk);
        p
    });
    std::iter::once(first).chain(rest).collect()
}

pub(crate) struct Channel {
    transport: Box<dyn Transport>,
    cid: [u8; 4],
    capabilities: u8,
}

impl Channel {
    pub fn open(transport: Box<dyn Transport>, cancel: &AtomicBool) -> Result<Self, Error> {
        let mut channel = Self { transport, cid: BROADCAST, capabilities: 0 };
        let nonce: [u8; 8] = crate::random()?;
        let deadline = Instant::now() + INIT_TIMEOUT;
        channel.send(INIT, &nonce)?;
        loop {
            let reply = channel.receive(INIT, deadline, cancel)?;
            if reply.len() >= 17 && reply[..8] == nonce {
                channel.cid.copy_from_slice(&reply[8..12]);
                channel.capabilities = reply[16];
                return Ok(channel);
            }
        }
    }

    pub fn supports_cbor(&self) -> bool {
        self.capabilities & CAPABILITY_CBOR != 0
    }

    pub fn call(&mut self, command: u8, data: &[u8], deadline: Instant, cancel: &AtomicBool) -> Result<Vec<u8>, Error> {
        if cancel.load(Ordering::SeqCst) {
            return Err(Error::Cancelled);
        }
        self.send(command, data)?;
        self.receive(command, deadline, cancel)
    }

    fn send(&mut self, command: u8, data: &[u8]) -> Result<(), Error> {
        if data.len() > MAX_MESSAGE {
            return Err(Error::Other);
        }
        packets(self.cid, command, data).iter().try_for_each(|p| self.transport.write(p)).map_err(|_| Error::Other)
    }

    fn receive(&mut self, command: u8, deadline: Instant, cancel: &AtomicBool) -> Result<Vec<u8>, Error> {
        let mut message: Option<(Vec<u8>, usize, u8)> = None;
        let mut stopping: Option<(Error, Instant)> = None;
        loop {
            match stopping {
                Some((why, until)) if Instant::now() >= until => return Err(why),
                None => {
                    let why = if cancel.load(Ordering::SeqCst) {
                        Some(Error::Cancelled)
                    } else {
                        (Instant::now() >= deadline).then_some(Error::Timeout)
                    };
                    if let Some(why) = why {
                        if command != CBOR {
                            return Err(why);
                        }
                        self.send(CANCEL, &[])?;
                        stopping = Some((why, Instant::now() + CANCEL_GRACE));
                    }
                }
                _ => {}
            }
            let Some(packet) = self.transport.read(POLL).map_err(|_| Error::Other)? else { continue };
            if packet[..4] != self.cid {
                continue;
            }
            if packet[4] & 0x80 != 0 {
                if packet[4] == KEEPALIVE {
                    continue;
                }
                if let Some((why, _)) = stopping {
                    return Err(why);
                }
                if packet[4] == ERROR || packet[4] != command {
                    return Err(Error::Other);
                }
                let len = usize::from(u16::from_be_bytes([packet[5], packet[6]]));
                if len > MAX_MESSAGE {
                    return Err(Error::Other);
                }
                message = Some((packet[7..7 + len.min(PACKET - 7)].to_vec(), len, 0));
            } else if let Some((data, len, seq)) = &mut message {
                if packet[4] != *seq {
                    return Err(Error::Other);
                }
                *seq += 1;
                let take = (*len - data.len()).min(PACKET - 5);
                data.extend_from_slice(&packet[5..5 + take]);
            }
            if message.as_ref().is_some_and(|(data, len, _)| data.len() >= *len) {
                return match stopping {
                    Some((why, _)) => Err(why),
                    None => Ok(message.take().map(|m| m.0).unwrap_or_default()),
                };
            }
        }
    }
}
