use std::time::Duration;

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

use crate::Error;

pub const ORIGIN: &str = "https://discord.com";
pub const RP_ID: &str = "discord.com";
const DEFAULT_TIMEOUT_MS: u64 = 60_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verification {
    Required,
    Preferred,
    Discouraged,
}

#[derive(Debug)]
pub struct Request {
    pub challenge: Vec<u8>,
    pub allow: Vec<Vec<u8>>,
    pub verification: Verification,
    pub timeout: Duration,
}

#[derive(Deserialize)]
struct Outer {
    #[serde(rename = "publicKey")]
    public_key: Options,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Options {
    challenge: String,
    rp_id: Option<String>,
    #[serde(default)]
    allow_credentials: Vec<Descriptor>,
    user_verification: Option<String>,
    timeout: Option<u64>,
}

#[derive(Deserialize)]
struct Descriptor {
    id: String,
}

fn decode(s: &str) -> Result<Vec<u8>, Error> {
    URL_SAFE_NO_PAD.decode(s.trim_end_matches('=')).map_err(|_| Error::Other)
}

pub(crate) fn encode(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

impl Request {
    pub fn parse(options: &str) -> Result<Self, Error> {
        let o = serde_json::from_str::<Outer>(options).map_err(|_| Error::Other)?.public_key;
        if o.rp_id.as_deref().is_some_and(|id| id != RP_ID) {
            return Err(Error::Other);
        }
        let challenge = decode(&o.challenge)?;
        if challenge.is_empty() {
            return Err(Error::Other);
        }
        Ok(Self {
            challenge,
            allow: o.allow_credentials.iter().map(|d| decode(&d.id)).collect::<Result<_, _>>()?,
            verification: match o.user_verification.as_deref() {
                Some("required") => Verification::Required,
                Some("discouraged") => Verification::Discouraged,
                _ => Verification::Preferred,
            },
            timeout: Duration::from_millis(o.timeout.unwrap_or(DEFAULT_TIMEOUT_MS).clamp(10_000, 120_000)),
        })
    }

    pub fn client_data_json(&self) -> String {
        format!(r#"{{"type":"webauthn.get","challenge":"{}","origin":"{ORIGIN}","crossOrigin":false}}"#, encode(&self.challenge))
    }

    pub fn client_data_hash(&self) -> [u8; 32] {
        Sha256::digest(self.client_data_json()).into()
    }
}

pub(crate) fn rp_id_hash() -> [u8; 32] {
    Sha256::digest(RP_ID).into()
}

pub(crate) struct Assertion {
    pub credential: Vec<u8>,
    pub authenticator_data: Vec<u8>,
    pub signature: Vec<u8>,
    pub user_handle: Option<Vec<u8>>,
    pub attachment: &'static str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Code {
    authenticator_attachment: &'static str,
    client_extension_results: std::collections::BTreeMap<String, String>,
    id: String,
    raw_id: String,
    response: Response,
    r#type: &'static str,
}

#[derive(Serialize)]
struct Response {
    #[serde(rename = "authenticatorData")]
    authenticator_data: String,
    #[serde(rename = "clientDataJSON")]
    client_data_json: String,
    signature: String,
    #[serde(rename = "userHandle", skip_serializing_if = "Option::is_none")]
    user_handle: Option<String>,
}

impl Assertion {
    pub fn code(&self, request: &Request) -> Result<String, Error> {
        if self.authenticator_data.len() < 37 || self.authenticator_data[..32] != rp_id_hash() {
            return Err(Error::Other);
        }
        let id = encode(&self.credential);
        serde_json::to_string(&Code {
            authenticator_attachment: self.attachment,
            client_extension_results: Default::default(),
            raw_id: id.clone(),
            id,
            response: Response {
                authenticator_data: encode(&self.authenticator_data),
                client_data_json: encode(request.client_data_json().as_bytes()),
                signature: encode(&self.signature),
                user_handle: self.user_handle.as_deref().map(encode),
            },
            r#type: "public-key",
        })
        .map_err(|_| Error::Other)
    }
}
