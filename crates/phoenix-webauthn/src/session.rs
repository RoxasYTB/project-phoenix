use std::{sync::atomic::AtomicBool, time::Instant};

use crate::{
    Devices, Error,
    ctap2::{self, INVALID_CREDENTIAL, Info, NO_CREDENTIALS, PIN_REQUIRED, Query, UV_BLOCKED, UV_INVALID},
    ctaphid::Channel,
    pin,
    request::{Request, Verification},
    u2f,
};

type Batches = Vec<Vec<Vec<u8>>>;

struct Key {
    channel: Channel,
    info: Option<Info>,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Match {
    Unlikely,
    Unknown,
    Holds,
}

fn batches(request: &Request, info: Option<&Info>) -> Batches {
    if request.allow.is_empty() {
        return vec![Vec::new()];
    }
    let (max_list, max_id) = info.map_or((1, 255), |i| (i.max_list, i.max_id));
    let usable: Vec<_> = request.allow.iter().filter(|id| id.len() <= max_id).cloned().collect();
    usable.chunks(max_list).map(<[_]>::to_vec).collect()
}

fn probe(key: &mut Key, request: &Request, alone: bool, deadline: Instant, cancel: &AtomicBool) -> Result<(Match, Batches), Error> {
    let hash = request.client_data_hash();
    let all = batches(request, key.info.as_ref());
    let mut verdict = Match::Unlikely;
    for batch in &all {
        match &key.info {
            Some(_) => {
                let query = Query { client_data_hash: &hash, allow: batch, presence: false, built_in_uv: false, auth: None };
                match ctap2::get_assertion(&mut key.channel, query, deadline, cancel)? {
                    Ok(_) => return Ok((Match::Holds, vec![batch.clone()])),
                    Err(NO_CREDENTIALS | INVALID_CREDENTIAL) => {}
                    Err(_) => verdict = Match::Unknown,
                }
            }
            None => {
                for id in batch {
                    if u2f::knows(&mut key.channel, &hash, id, deadline, cancel)? {
                        return Ok((Match::Holds, vec![vec![id.clone()]]));
                    }
                }
            }
        }
    }
    let protected = alone && request.verification != Verification::Discouraged && key.info.as_ref().is_some_and(|i| i.client_pin);
    if protected && !all.is_empty() {
        verdict = Match::Unknown;
    }
    Ok((verdict, all))
}

fn ask_pin(key: &mut Key, deadline: Instant, cancel: &AtomicBool) -> Error {
    let Some(info) = key.info.as_ref().filter(|i| i.client_pin) else { return Error::PinNotSet };
    match pin::retries(&mut key.channel, info, deadline, cancel) {
        Ok(0) => Error::PinBlocked,
        Ok(left) => Error::PinRequired(Some(left)),
        Err(Error::Cancelled) => Error::Cancelled,
        Err(_) => Error::PinRequired(None),
    }
}

fn sign(key: &mut Key, request: &Request, batches: &[Vec<Vec<u8>>], entered: Option<&str>, deadline: Instant, cancel: &AtomicBool) -> Result<String, Error> {
    let hash = request.client_data_hash();
    let Some(info) = &key.info else {
        if request.verification == Verification::Required {
            return Err(Error::Other);
        }
        let id = batches.iter().flatten().next().ok_or(Error::NoCredential)?;
        return u2f::sign(&mut key.channel, &hash, id, deadline, cancel)?.code(request);
    };
    let wanted = request.verification != Verification::Discouraged || info.always_uv;
    let (mut built_in_uv, mut token) = (false, None);
    match entered {
        Some(entered) if info.client_pin => token = Some(pin::token(&mut key.channel, info, entered, deadline, cancel)?),
        _ if wanted && info.uv => built_in_uv = true,
        _ if wanted && info.client_pin => return Err(ask_pin(key, deadline, cancel)),
        _ if request.verification == Verification::Required => return Err(Error::PinNotSet),
        _ => {}
    }
    let protocol = info.protocol;
    for batch in batches {
        let auth = token.as_deref().map(|t| pin::authenticate(protocol, t, &hash)).transpose()?.map(|param| (param, protocol));
        let query = Query { client_data_hash: &hash, allow: batch, presence: true, built_in_uv, auth };
        match ctap2::get_assertion(&mut key.channel, query, deadline, cancel)? {
            Ok(assertion) => return assertion.code(request),
            Err(NO_CREDENTIALS) => {}
            Err(PIN_REQUIRED | UV_BLOCKED | UV_INVALID) if token.is_none() => return Err(ask_pin(key, deadline, cancel)),
            Err(status) => return Err(ctap2::failure(status)),
        }
    }
    Err(Error::NoCredential)
}

pub(crate) fn run(request: &Request, entered: Option<&str>, devices: Devices, cancel: &AtomicBool) -> Result<String, Error> {
    let deadline = Instant::now() + request.timeout;
    let seen = !devices.transports.is_empty();
    let mut keys = Vec::new();
    for transport in devices.transports {
        let opened = Channel::open(transport, cancel).and_then(|mut channel| {
            let info = match channel.supports_cbor() {
                true => Some(ctap2::info(&mut channel, deadline, cancel)?).filter(|i| i.fido2),
                false => None,
            };
            Ok(Key { channel, info })
        });
        match opened {
            Ok(key) => keys.push(key),
            Err(Error::Cancelled) => return Err(Error::Cancelled),
            Err(_) => {}
        }
    }
    if keys.is_empty() {
        return Err(match (seen, devices.denied) {
            (true, _) => Error::NoAnswer,
            (false, true) => Error::NoAccess,
            (false, false) => Error::NoDevice,
        });
    }
    let alone = keys.len() == 1;
    let mut best: Option<(Match, usize, Batches)> = None;
    let mut broken = None;
    for (i, key) in keys.iter_mut().enumerate() {
        match probe(key, request, alone, deadline, cancel) {
            Ok((found, batches)) => {
                if found > best.as_ref().map_or(Match::Unlikely, |b| b.0) {
                    best = Some((found, i, batches));
                }
            }
            Err(e @ (Error::Cancelled | Error::Timeout)) => return Err(e),
            Err(e) => broken = Some(e),
        }
    }
    let Some((_, i, batches)) = best else { return Err(broken.unwrap_or(Error::NoCredential)) };
    sign(&mut keys[i], request, &batches, entered, deadline, cancel)
}
