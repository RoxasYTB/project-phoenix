use std::{sync::atomic::AtomicBool, time::Instant};

pub(crate) use ciborium::value::Value;

use crate::{
    Error,
    ctaphid::{CBOR, Channel},
    request::{Assertion, RP_ID},
};

pub(crate) const GET_ASSERTION: u8 = 0x02;
pub(crate) const GET_INFO: u8 = 0x04;
pub(crate) const CLIENT_PIN: u8 = 0x06;

pub(crate) const NO_CREDENTIALS: u8 = 0x2e;
pub(crate) const INVALID_CREDENTIAL: u8 = 0x22;
pub(crate) const PIN_INVALID: u8 = 0x31;
pub(crate) const PIN_REQUIRED: u8 = 0x36;
pub(crate) const UV_BLOCKED: u8 = 0x3c;
pub(crate) const UV_INVALID: u8 = 0x3f;

pub(crate) fn failure(status: u8) -> Error {
    match status {
        NO_CREDENTIALS | INVALID_CREDENTIAL => Error::NoCredential,
        PIN_INVALID => Error::PinInvalid(0),
        0x32 => Error::PinBlocked,
        0x34 => Error::PinUnplug,
        0x35 => Error::PinNotSet,
        PIN_REQUIRED | UV_BLOCKED => Error::PinRequired(None),
        0x27 | 0x2d => Error::Cancelled,
        0x05 | 0x2f | 0x3a => Error::Timeout,
        _ => Error::Other,
    }
}

pub(crate) fn int(v: i64) -> Value {
    Value::Integer(v.into())
}

pub(crate) fn map<const N: usize>(entries: [(i64, Value); N]) -> Value {
    Value::Map(entries.into_iter().map(|(k, v)| (int(k), v)).collect())
}

fn text_map(entries: Vec<(&str, Value)>) -> Value {
    Value::Map(entries.into_iter().map(|(k, v)| (Value::Text(k.to_owned()), v)).collect())
}

pub(crate) fn field(value: &Value, key: i64) -> Option<&Value> {
    value.as_map()?.iter().find(|(k, _)| k.as_integer().is_some_and(|i| i == key.into())).map(|(_, v)| v)
}

fn named<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    value.as_map()?.iter().find(|(k, _)| k.as_text() == Some(key)).map(|(_, v)| v)
}

pub(crate) fn number(value: Option<&Value>) -> Option<u64> {
    value?.as_integer()?.try_into().ok()
}

pub(crate) fn bytes(value: Option<&Value>) -> Option<Vec<u8>> {
    value?.as_bytes().cloned()
}

pub(crate) fn command(channel: &mut Channel, code: u8, body: Option<Value>, deadline: Instant, cancel: &AtomicBool) -> Result<Result<Value, u8>, Error> {
    let mut data = vec![code];
    if let Some(body) = body {
        ciborium::into_writer(&body, &mut data).map_err(|_| Error::Other)?;
    }
    let reply = channel.call(CBOR, &data, deadline, cancel)?;
    match reply.split_first() {
        Some((0, [])) => Ok(Ok(Value::Map(Vec::new()))),
        Some((0, body)) => ciborium::from_reader(body).map(Ok).map_err(|_| Error::Other),
        Some((&status, _)) => Ok(Err(status)),
        None => Err(Error::Other),
    }
}

#[derive(Debug)]
pub(crate) struct Info {
    pub fido2: bool,
    pub client_pin: bool,
    pub uv: bool,
    pub always_uv: bool,
    pub permissions: bool,
    pub protocol: u8,
    pub max_list: usize,
    pub max_id: usize,
}

pub(crate) fn info(channel: &mut Channel, deadline: Instant, cancel: &AtomicBool) -> Result<Info, Error> {
    let reply = command(channel, GET_INFO, None, deadline, cancel)?.map_err(failure)?;
    let option = |name| field(&reply, 4).and_then(|o| named(o, name)).and_then(Value::as_bool) == Some(true);
    let list = |key| field(&reply, key).and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    Ok(Info {
        fido2: list(1).iter().any(|v| v.as_text().is_some_and(|t| t.starts_with("FIDO_2"))),
        client_pin: option("clientPin"),
        uv: option("uv"),
        always_uv: option("alwaysUv"),
        permissions: option("pinUvAuthToken"),
        protocol: list(6).iter().filter_map(|v| number(Some(v))).find(|p| matches!(p, 1 | 2)).map_or(1, |p| p as u8),
        max_list: number(field(&reply, 7)).map_or(1, |n| n.clamp(1, 64) as usize),
        max_id: number(field(&reply, 8)).map_or(usize::MAX, |n| n as usize),
    })
}

pub(crate) struct Query<'a> {
    pub client_data_hash: &'a [u8; 32],
    pub allow: &'a [Vec<u8>],
    pub presence: bool,
    pub built_in_uv: bool,
    pub auth: Option<(Vec<u8>, u8)>,
}

pub(crate) fn get_assertion(channel: &mut Channel, query: Query, deadline: Instant, cancel: &AtomicBool) -> Result<Result<Assertion, u8>, Error> {
    let mut body = vec![(int(1), Value::Text(RP_ID.to_owned())), (int(2), Value::Bytes(query.client_data_hash.to_vec()))];
    if !query.allow.is_empty() {
        let list = query.allow.iter().map(|id| text_map(vec![("id", Value::Bytes(id.clone())), ("type", Value::Text("public-key".to_owned()))])).collect();
        body.push((int(3), Value::Array(list)));
    }
    let mut options = Vec::new();
    if !query.presence {
        options.push(("up", Value::Bool(false)));
    }
    if query.built_in_uv {
        options.push(("uv", Value::Bool(true)));
    }
    if !options.is_empty() {
        body.push((int(5), text_map(options)));
    }
    if let Some((param, protocol)) = query.auth {
        body.push((int(6), Value::Bytes(param)));
        body.push((int(7), int(protocol.into())));
    }
    let reply = match command(channel, GET_ASSERTION, Some(Value::Map(body)), deadline, cancel)? {
        Ok(reply) => reply,
        Err(status) => return Ok(Err(status)),
    };
    let credential = match field(&reply, 1).and_then(|c| named(c, "id")) {
        Some(id) => id.as_bytes().cloned(),
        None => (query.allow.len() == 1).then(|| query.allow[0].clone()),
    };
    Ok(Ok(Assertion {
        credential: credential.ok_or(Error::Other)?,
        authenticator_data: bytes(field(&reply, 2)).ok_or(Error::Other)?,
        signature: bytes(field(&reply, 3)).ok_or(Error::Other)?,
        user_handle: field(&reply, 4).and_then(|u| named(u, "id")).and_then(|v| v.as_bytes().cloned()),
        attachment: "cross-platform",
    }))
}
