use std::{sync::atomic::AtomicBool, time::Instant};

use aes::{
    Aes256,
    cipher::{BlockDecryptMut, BlockEncryptMut, KeyIvInit, block_padding::NoPadding},
};
use hmac::{Hmac, Mac};
use p256::{EncodedPoint, PublicKey, SecretKey, elliptic_curve::sec1::{FromEncodedPoint, ToEncodedPoint}};
use sha2::{Digest as _, Sha256};
use zeroize::Zeroizing;

use crate::{
    Error,
    ctap2::{self, CLIENT_PIN, Info, PIN_INVALID, Value, int, map},
    ctaphid::Channel,
    request::RP_ID,
};

const GET_RETRIES: i64 = 1;
const GET_KEY_AGREEMENT: i64 = 2;
const GET_PIN_TOKEN: i64 = 5;
const GET_TOKEN_WITH_PERMISSIONS: i64 = 9;
const PERMISSION_GET_ASSERTION: i64 = 2;

pub(crate) struct Shared {
    protocol: u8,
    cipher: Zeroizing<[u8; 32]>,
}

impl Shared {
    pub fn new(protocol: u8, z: &[u8]) -> Result<Self, Error> {
        let mut cipher = Zeroizing::new([0; 32]);
        if protocol == 2 {
            let kdf = hkdf::Hkdf::<Sha256>::new(Some(&[0; 32]), z);
            kdf.expand(b"CTAP2 AES key", cipher.as_mut()).map_err(|_| Error::Other)?;
        } else {
            let key: [u8; 32] = Sha256::digest(z).into();
            *cipher = key;
        }
        Ok(Self { protocol, cipher })
    }

    pub fn encrypt(&self, plain: &[u8]) -> Result<Vec<u8>, Error> {
        let iv: [u8; 16] = if self.protocol == 2 { crate::random()? } else { [0; 16] };
        let body = cbc::Encryptor::<Aes256>::new((&*self.cipher).into(), &iv.into()).encrypt_padded_vec_mut::<NoPadding>(plain);
        Ok(if self.protocol == 2 { [iv.as_slice(), &body].concat() } else { body })
    }

    pub fn decrypt(&self, data: &[u8]) -> Result<Zeroizing<Vec<u8>>, Error> {
        let (iv, body) = if self.protocol == 2 { data.split_at_checked(16).ok_or(Error::Other)? } else { (&[0; 16][..], data) };
        cbc::Decryptor::<Aes256>::new((&*self.cipher).into(), iv.into())
            .decrypt_padded_vec_mut::<NoPadding>(body)
            .map(Zeroizing::new)
            .map_err(|_| Error::Other)
    }
}

pub(crate) fn authenticate(protocol: u8, key: &[u8], message: &[u8]) -> Result<Vec<u8>, Error> {
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(key).map_err(|_| Error::Other)?;
    mac.update(message);
    let mut out = mac.finalize().into_bytes().to_vec();
    if protocol != 2 {
        out.truncate(16);
    }
    Ok(out)
}

pub(crate) fn secret_key() -> Result<SecretKey, Error> {
    for _ in 0..8 {
        if let Ok(key) = SecretKey::from_slice(Zeroizing::new(crate::random::<32>()?).as_ref()) {
            return Ok(key);
        }
    }
    Err(Error::Other)
}

pub(crate) fn cose(key: &PublicKey) -> Result<Value, Error> {
    let point = key.to_encoded_point(false);
    let (Some(x), Some(y)) = (point.x(), point.y()) else { return Err(Error::Other) };
    Ok(map([(1, int(2)), (3, int(-25)), (-1, int(1)), (-2, Value::Bytes(x.to_vec())), (-3, Value::Bytes(y.to_vec()))]))
}

pub(crate) fn from_cose(value: &Value) -> Result<PublicKey, Error> {
    let coordinate = |k| ctap2::bytes(ctap2::field(value, k)).filter(|b| b.len() == 32).ok_or(Error::Other);
    let (x, y) = (coordinate(-2)?, coordinate(-3)?);
    let point = EncodedPoint::from_affine_coordinates(x.as_slice().into(), y.as_slice().into(), false);
    Option::from(PublicKey::from_encoded_point(&point)).ok_or(Error::Other)
}

pub(crate) fn agree(protocol: u8, ours: &SecretKey, theirs: &PublicKey) -> Result<Shared, Error> {
    let z = p256::ecdh::diffie_hellman(ours.to_nonzero_scalar(), theirs.as_affine());
    Shared::new(protocol, z.raw_secret_bytes())
}

pub(crate) fn retries(channel: &mut Channel, info: &Info, deadline: Instant, cancel: &AtomicBool) -> Result<u8, Error> {
    let body = map([(1, int(info.protocol.into())), (2, int(GET_RETRIES))]);
    let reply = ctap2::command(channel, CLIENT_PIN, Some(body), deadline, cancel)?.map_err(ctap2::failure)?;
    ctap2::number(ctap2::field(&reply, 3)).map(|n| n.min(255) as u8).ok_or(Error::Other)
}

pub(crate) fn token(channel: &mut Channel, info: &Info, pin: &str, deadline: Instant, cancel: &AtomicBool) -> Result<Zeroizing<Vec<u8>>, Error> {
    let protocol = int(info.protocol.into());
    let body = map([(1, protocol.clone()), (2, int(GET_KEY_AGREEMENT))]);
    let reply = ctap2::command(channel, CLIENT_PIN, Some(body), deadline, cancel)?.map_err(ctap2::failure)?;
    let theirs = from_cose(ctap2::field(&reply, 1).ok_or(Error::Other)?)?;
    let ours = secret_key()?;
    let shared = agree(info.protocol, &ours, &theirs)?;
    let hash = Zeroizing::new(<[u8; 32]>::from(Sha256::digest(pin.as_bytes())));
    let mut entries = vec![(1, protocol), (2, int(GET_PIN_TOKEN)), (3, cose(&ours.public_key())?), (6, Value::Bytes(shared.encrypt(&hash[..16])?))];
    if info.permissions {
        entries[1].1 = int(GET_TOKEN_WITH_PERMISSIONS);
        entries.push((9, int(PERMISSION_GET_ASSERTION)));
        entries.push((10, Value::Text(RP_ID.to_owned())));
    }
    let body = Value::Map(entries.into_iter().map(|(k, v)| (int(k), v)).collect());
    match ctap2::command(channel, CLIENT_PIN, Some(body), deadline, cancel)? {
        Ok(reply) => shared.decrypt(&ctap2::bytes(ctap2::field(&reply, 2)).ok_or(Error::Other)?),
        Err(PIN_INVALID) => Err(match retries(channel, info, deadline, cancel)? {
            0 => Error::PinBlocked,
            left => Error::PinInvalid(left),
        }),
        Err(status) => Err(ctap2::failure(status)),
    }
}
