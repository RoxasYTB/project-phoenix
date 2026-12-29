use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

use crate::{
    Error,
    ctaphid::{Channel, MSG},
    request::{Assertion, rp_id_hash},
};

const AUTHENTICATE: u8 = 0x02;
const CHECK_ONLY: u8 = 0x07;
const ENFORCE_PRESENCE: u8 = 0x03;
const OK: u16 = 0x9000;
const CONDITIONS_NOT_SATISFIED: u16 = 0x6985;
const RETRY: Duration = Duration::from_millis(100);

fn apdu(control: u8, client_data_hash: &[u8; 32], handle: &[u8]) -> Option<Vec<u8>> {
    let handle_len = u8::try_from(handle.len()).ok()?;
    let data = [client_data_hash.as_slice(), &rp_id_hash(), &[handle_len], handle].concat();
    let mut out = vec![0, AUTHENTICATE, control, 0, 0];
    out.extend_from_slice(&(data.len() as u16).to_be_bytes());
    out.extend_from_slice(&data);
    out.extend_from_slice(&[0, 0]);
    Some(out)
}

fn exchange(channel: &mut Channel, request: &[u8], deadline: Instant, cancel: &AtomicBool) -> Result<(Vec<u8>, u16), Error> {
    let mut reply = channel.call(MSG, request, deadline, cancel)?;
    let at = reply.len().checked_sub(2).ok_or(Error::Other)?;
    let status = u16::from_be_bytes([reply[at], reply[at + 1]]);
    reply.truncate(at);
    Ok((reply, status))
}

pub(crate) fn knows(channel: &mut Channel, client_data_hash: &[u8; 32], handle: &[u8], deadline: Instant, cancel: &AtomicBool) -> Result<bool, Error> {
    let Some(request) = apdu(CHECK_ONLY, client_data_hash, handle) else { return Ok(false) };
    let (_, status) = exchange(channel, &request, deadline, cancel)?;
    Ok(matches!(status, OK | CONDITIONS_NOT_SATISFIED))
}

pub(crate) fn sign(channel: &mut Channel, client_data_hash: &[u8; 32], handle: &[u8], deadline: Instant, cancel: &AtomicBool) -> Result<Assertion, Error> {
    let request = apdu(ENFORCE_PRESENCE, client_data_hash, handle).ok_or(Error::NoCredential)?;
    loop {
        let (reply, status) = exchange(channel, &request, deadline, cancel)?;
        match status {
            OK if reply.len() > 5 => {
                let mut authenticator_data = rp_id_hash().to_vec();
                authenticator_data.extend_from_slice(&reply[..5]);
                return Ok(Assertion { credential: handle.to_vec(), authenticator_data, signature: reply[5..].to_vec(), user_handle: None, attachment: "cross-platform" });
            }
            CONDITIONS_NOT_SATISFIED => {
                if cancel.load(Ordering::SeqCst) {
                    return Err(Error::Cancelled);
                }
                if Instant::now() >= deadline {
                    return Err(Error::Timeout);
                }
                std::thread::sleep(RETRY);
            }
            _ => return Err(Error::Other),
        }
    }
}
