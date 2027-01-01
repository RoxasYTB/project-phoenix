use std::{
    collections::VecDeque,
    io,
    sync::{Arc, Mutex, atomic::{AtomicBool, Ordering}},
    time::Duration,
};

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use p256::ecdsa::{Signature, SigningKey, VerifyingKey, signature::{Signer as _, Verifier as _}};
use serde_json::{Value as Json, json};
use sha2::{Digest as _, Sha256};

use crate::{
    Devices, Error, PACKET, Transport,
    ctap2::{self, Value, int, map},
    ctaphid::{CANCEL, CBOR, ERROR, INIT, KEEPALIVE, MSG, packets},
    pin,
    request::rp_id_hash,
};

const PIN: &str = "1234";
const TOKEN: [u8; 32] = [7; 32];
const CHALLENGE: &[u8] = b"server-challenge";

#[derive(Clone, Copy, PartialEq)]
enum Touch {
    Given,
    Never,
}

#[derive(Clone)]
struct Fake {
    credential: Vec<u8>,
    u2f: bool,
    pin: bool,
    protocol: u8,
    permissions: bool,
    retries: u8,
    touch: Touch,
    u2f_waits: u8,
    info_fails: bool,
}

impl Default for Fake {
    fn default() -> Self {
        Self { credential: (0..80).collect(), u2f: false, pin: false, protocol: 1, permissions: false, retries: 8, touch: Touch::Given, u2f_waits: 2, info_fails: false }
    }
}

struct State {
    fake: Fake,
    incoming: Option<([u8; 4], u8, Vec<u8>, usize)>,
    outgoing: VecDeque<[u8; PACKET]>,
    agreement: p256::SecretKey,
    signing: SigningKey,
    log: Vec<String>,
    longest_request: usize,
}

#[derive(Clone)]
struct Key(Arc<Mutex<State>>);

const CID: [u8; 4] = [1, 2, 3, 4];

impl Key {
    fn new(fake: Fake) -> Self {
        Self(Arc::new(Mutex::new(State {
            fake,
            incoming: None,
            outgoing: VecDeque::new(),
            agreement: pin::secret_key().unwrap(),
            signing: SigningKey::from(pin::secret_key().unwrap()),
            log: Vec::new(),
            longest_request: 0,
        })))
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.0.lock().unwrap()
    }

    fn credential(&self) -> Vec<u8> {
        self.state().fake.credential.clone()
    }

    fn count(&self, entry: &str) -> usize {
        self.state().log.iter().filter(|e| *e == entry).count()
    }
}

impl Transport for Key {
    fn write(&mut self, packet: &[u8; PACKET]) -> io::Result<()> {
        let mut s = self.state();
        let cid: [u8; 4] = packet[..4].try_into().unwrap();
        if packet[4] & 0x80 != 0 {
            let len = usize::from(u16::from_be_bytes([packet[5], packet[6]]));
            s.incoming = Some((cid, packet[4], packet[7..7 + len.min(57)].to_vec(), len));
        } else if let Some((_, _, data, len)) = &mut s.incoming {
            let take = (*len - data.len()).min(59);
            data.extend_from_slice(&packet[5..5 + take]);
        }
        if s.incoming.as_ref().is_some_and(|(_, _, data, len)| data.len() == *len) {
            let (cid, command, data, _) = s.incoming.take().unwrap();
            s.longest_request = s.longest_request.max(data.len());
            s.handle(cid, command, &data);
        }
        Ok(())
    }

    fn read(&mut self, _timeout: Duration) -> io::Result<Option<[u8; PACKET]>> {
        let next = self.state().outgoing.pop_front();
        if next.is_none() {
            std::thread::sleep(Duration::from_millis(1));
        }
        Ok(next)
    }
}

impl State {
    fn reply(&mut self, cid: [u8; 4], command: u8, data: &[u8]) {
        self.outgoing.extend(packets(cid, command, data));
    }

    fn handle(&mut self, cid: [u8; 4], command: u8, data: &[u8]) {
        match command {
            INIT => {
                let capabilities = if self.fake.u2f { 0 } else { 0x04 };
                let reply = [data, &CID, &[2, 1, 0, 0, capabilities]].concat();
                self.reply([9, 9, 9, 9], INIT, &[0; 17]);
                self.reply(cid, INIT, &reply);
            }
            CANCEL => {
                self.log.push("cancel".into());
                self.reply(cid, CBOR, &[0x2d]);
            }
            CBOR if !self.fake.u2f => {
                let body: Value = if data.len() > 1 { ciborium::from_reader(&data[1..]).unwrap() } else { Value::Null };
                self.reply(cid, KEEPALIVE, &[1]);
                let answer = match data[0] {
                    ctap2::GET_INFO if self.fake.info_fails => Err(0x06),
                    ctap2::GET_INFO => Ok(self.info()),
                    ctap2::CLIENT_PIN => self.client_pin(&body),
                    ctap2::GET_ASSERTION => match self.assertion(&body) {
                        Some(answer) => answer,
                        None => return,
                    },
                    _ => Err(0x01),
                };
                match answer {
                    Ok(value) => {
                        let mut out = vec![0];
                        ciborium::into_writer(&value, &mut out).unwrap();
                        self.reply(cid, CBOR, &out);
                    }
                    Err(status) => self.reply(cid, CBOR, &[status]),
                }
            }
            MSG if self.fake.u2f => {
                let reply = self.u2f(data);
                self.reply(cid, MSG, &reply);
            }
            _ => self.reply(cid, ERROR, &[1]),
        }
    }

    fn info(&self) -> Value {
        let text = |s: &str| Value::Text(s.into());
        let options = Value::Map(vec![
            (text("clientPin"), Value::Bool(self.fake.pin)),
            (text("pinUvAuthToken"), Value::Bool(self.fake.permissions)),
        ]);
        map([
            (1, Value::Array(vec![text("U2F_V2"), text("FIDO_2_0")])),
            (4, options),
            (6, Value::Array(vec![int(self.fake.protocol.into())])),
        ])
    }

    fn client_pin(&mut self, body: &Value) -> Result<Value, u8> {
        let get = |k| ctap2::field(body, k);
        assert_eq!(ctap2::number(get(1)), Some(self.fake.protocol.into()));
        match ctap2::number(get(2)).unwrap() {
            1 => Ok(map([(3, int(self.fake.retries.into()))])),
            2 => Ok(map([(1, pin::cose(&self.agreement.public_key()).unwrap())])),
            sub @ (5 | 9) => {
                assert_eq!(sub == 9, self.fake.permissions);
                if sub == 9 {
                    assert_eq!(ctap2::number(get(9)), Some(2));
                    assert_eq!(get(10).and_then(Value::as_text), Some("discord.com"));
                }
                self.log.push("pin".into());
                if self.fake.retries == 0 {
                    return Err(0x32);
                }
                let theirs = pin::from_cose(get(3).unwrap()).unwrap();
                let shared = pin::agree(self.fake.protocol, &self.agreement, &theirs).unwrap();
                let hash = shared.decrypt(&ctap2::bytes(get(6)).unwrap()).unwrap();
                if hash[..] != Sha256::digest(PIN)[..16] {
                    self.fake.retries -= 1;
                    return Err(0x31);
                }
                Ok(map([(2, Value::Bytes(shared.encrypt(&TOKEN).unwrap()))]))
            }
            _ => Err(0x01),
        }
    }

    fn assertion(&mut self, body: &Value) -> Option<Result<Value, u8>> {
        let get = |k| ctap2::field(body, k);
        assert_eq!(get(1).and_then(Value::as_text), Some("discord.com"));
        let hash = ctap2::bytes(get(2)).unwrap();
        let presence = get(5).is_none();
        self.log.push(if presence { "sign" } else { "probe" }.into());
        let listed = get(3).and_then(Value::as_array).is_some_and(|list| {
            list.iter().any(|d| d.as_map().unwrap().iter().any(|(_, v)| v.as_bytes() == Some(&self.fake.credential)))
        });
        if !listed {
            return Some(Err(ctap2::NO_CREDENTIALS));
        }
        let mut flags = u8::from(presence);
        if let Some(param) = ctap2::bytes(get(6)) {
            let protocol = ctap2::number(get(7)).unwrap() as u8;
            assert_eq!(param, pin::authenticate(protocol, &TOKEN, &hash).unwrap());
            flags |= 0x04;
        }
        if presence && self.fake.touch == Touch::Never {
            self.reply(CID, KEEPALIVE, &[2]);
            return None;
        }
        let auth_data = [rp_id_hash().as_slice(), &[flags], &[0, 0, 0, 5]].concat();
        let signature: Signature = self.signing.sign(&[auth_data.as_slice(), &hash].concat());
        Some(Ok(map([
            (2, Value::Bytes(auth_data)),
            (3, Value::Bytes(signature.to_der().as_bytes().to_vec())),
            (4, Value::Map(vec![(Value::Text("id".into()), Value::Bytes(b"user".to_vec()))])),
        ])))
    }

    fn u2f(&mut self, apdu: &[u8]) -> Vec<u8> {
        assert_eq!((apdu[0], apdu[1]), (0, 2));
        let data = &apdu[7..apdu.len() - 2];
        assert_eq!(usize::from(u16::from_be_bytes([apdu[5], apdu[6]])), data.len());
        let (hash, application, handle) = (&data[..32], &data[32..64], &data[65..]);
        assert_eq!(application, rp_id_hash());
        self.log.push(if apdu[2] == 7 { "probe" } else { "sign" }.into());
        if handle != self.fake.credential {
            return vec![0x6a, 0x80];
        }
        if apdu[2] == 7 || self.fake.touch == Touch::Never {
            return vec![0x69, 0x85];
        }
        if self.fake.u2f_waits > 0 {
            self.fake.u2f_waits -= 1;
            return vec![0x69, 0x85];
        }
        let counter = [0, 0, 0, 9];
        let signature: Signature = self.signing.sign(&[application, &[1], &counter, hash].concat());
        [&[1][..], &counter, signature.to_der().as_bytes(), &[0x90, 0]].concat()
    }
}

fn options(credential: &[u8], verification: &str) -> String {
    let other = B64.encode([42; 32]);
    json!({"publicKey": {
        "challenge": B64.encode(CHALLENGE),
        "rpId": "discord.com",
        "timeout": 60000,
        "userVerification": verification,
        "allowCredentials": [{"type": "public-key", "id": other}, {"type": "public-key", "id": B64.encode(credential)}],
    }})
    .to_string()
}

fn run(keys: &[&Key], options: &str, pin: Option<&str>) -> Result<String, Error> {
    let devices = Devices { transports: keys.iter().map(|k| Box::new((*k).clone()) as Box<dyn Transport>).collect(), denied: false };
    crate::assert(options, pin, devices, &AtomicBool::new(false))
}

fn verify(code: &str, key: &Key) -> (Json, u8) {
    let code: Json = serde_json::from_str(code).unwrap();
    let part = |name: &str| B64.decode(code["response"][name].as_str().unwrap()).unwrap();
    let client_data = part("clientDataJSON");
    let auth_data = part("authenticatorData");
    let signed = [auth_data.as_slice(), &Sha256::digest(&client_data)].concat();
    let signature = Signature::from_der(&part("signature")).unwrap();
    VerifyingKey::from(&key.state().signing).verify(&signed, &signature).unwrap();
    assert_eq!(code["rawId"], B64.encode(key.credential()));
    assert_eq!(code["id"], code["rawId"]);
    (code, auth_data[32])
}

#[test]
fn the_signature_covers_the_exact_client_data() {
    let key = Key::new(Fake::default());
    let raw = run(&[&key], &options(&key.credential(), "discouraged"), None).unwrap();
    let (code, flags) = verify(&raw, &key);
    assert_eq!(flags, 1);
    let expected = format!(r#"{{"type":"webauthn.get","challenge":"{}","origin":"https://discord.com","crossOrigin":false}}"#, B64.encode(CHALLENGE));
    assert_eq!(B64.decode(code["response"]["clientDataJSON"].as_str().unwrap()).unwrap(), expected.as_bytes());
    assert!(raw.starts_with(r#"{"authenticatorAttachment":"cross-platform","clientExtensionResults":{},"id":""#));
    assert!(raw.ends_with(r#""type":"public-key"}"#));
    assert_eq!(code["response"]["userHandle"], B64.encode(b"user"));
    assert!(!raw.contains('='));
    assert!(key.state().longest_request > 57, "the request was not fragmented");
    assert_eq!((key.count("probe"), key.count("sign"), key.count("pin")), (2, 1, 0));
}

#[test]
fn the_key_holding_the_credential_is_the_one_asked_to_sign() {
    let other = Key::new(Fake { credential: vec![1; 32], ..Default::default() });
    let mine = Key::new(Fake::default());
    let raw = run(&[&other, &mine], &options(&mine.credential(), "discouraged"), None).unwrap();
    verify(&raw, &mine);
    assert_eq!((other.count("sign"), mine.count("sign")), (0, 1));
}

#[test]
fn both_pin_protocols_give_a_verified_assertion() {
    for (protocol, permissions) in [(1, false), (2, false), (2, true)] {
        let key = Key::new(Fake { pin: true, protocol, permissions, ..Default::default() });
        let options = options(&key.credential(), "preferred");
        assert_eq!(run(&[&key], &options, None), Err(Error::PinRequired(Some(8))));
        assert_eq!((key.count("pin"), key.count("sign")), (0, 0));
        let raw = run(&[&key], &options, Some(PIN)).unwrap();
        assert_eq!(verify(&raw, &key).1, 5, "protocol {protocol}");
    }
}

#[test]
fn a_wrong_pin_is_tried_once_and_counts_down_to_a_block() {
    let key = Key::new(Fake { pin: true, protocol: 2, retries: 2, ..Default::default() });
    let options = options(&key.credential(), "required");
    assert_eq!(run(&[&key], &options, Some("0000")), Err(Error::PinInvalid(1)));
    assert_eq!(key.count("pin"), 1);
    assert_eq!(run(&[&key], &options, Some("0000")), Err(Error::PinBlocked));
    assert_eq!(run(&[&key], &options, None), Err(Error::PinBlocked));
    assert_eq!(run(&[&key], &options, Some(PIN)), Err(Error::PinBlocked));
    assert_eq!(key.count("sign"), 0);
}

#[test]
fn missing_keys_and_credentials_are_told_apart() {
    let request = options(&[5; 32], "discouraged");
    assert_eq!(run(&[], &request, None), Err(Error::NoDevice));
    let denied = Devices { transports: Vec::new(), denied: true };
    assert_eq!(crate::assert(&request, None, denied, &AtomicBool::new(false)), Err(Error::NoAccess));
    let key = Key::new(Fake::default());
    assert_eq!(run(&[&key], &request, None), Err(Error::NoCredential));
    assert_eq!(key.count("sign"), 0);
    let unverifiable = options(&key.credential(), "required");
    assert_eq!(run(&[&key], &unverifiable, None), Err(Error::PinNotSet));
}

struct Taken;

impl Transport for Taken {
    fn write(&mut self, _packet: &[u8; PACKET]) -> io::Result<()> {
        Err(io::ErrorKind::ResourceBusy.into())
    }

    fn read(&mut self, _timeout: Duration) -> io::Result<Option<[u8; PACKET]>> {
        Ok(None)
    }
}

#[test]
fn a_key_that_is_seen_but_does_not_answer_is_not_reported_missing() {
    let request = options(&[5; 32], "discouraged");
    let taken = Devices { transports: vec![Box::new(Taken)], denied: false };
    assert_eq!(crate::assert(&request, None, taken, &AtomicBool::new(false)), Err(Error::NoAnswer));
    let key = Key::new(Fake { info_fails: true, ..Default::default() });
    assert_eq!(run(&[&key], &request, None), Err(Error::NoAnswer));
    assert_eq!(key.count("sign"), 0);
}

#[test]
fn cancelling_reaches_the_key_while_it_waits_for_a_touch() {
    let key = Key::new(Fake { touch: Touch::Never, ..Default::default() });
    let request = options(&key.credential(), "discouraged");
    let cancel = Arc::new(AtomicBool::new(false));
    let worker = {
        let (key, cancel) = (key.clone(), cancel.clone());
        std::thread::spawn(move || crate::assert(&request, None, Devices { transports: vec![Box::new(key)], denied: false }, &cancel))
    };
    while key.count("sign") == 0 {
        std::thread::sleep(Duration::from_millis(1));
    }
    cancel.store(true, Ordering::SeqCst);
    assert_eq!(worker.join().unwrap(), Err(Error::Cancelled));
    assert_eq!(key.count("cancel"), 1);
}

#[test]
fn an_old_u2f_key_signs_after_the_touch() {
    let key = Key::new(Fake { u2f: true, credential: vec![3; 64], ..Default::default() });
    let raw = run(&[&key], &options(&[3; 64], "preferred"), None).unwrap();
    let (code, flags) = verify(&raw, &key);
    assert_eq!(flags, 1);
    assert!(code["response"].get("userHandle").is_none());
    assert_eq!(key.count("sign"), 3);
    assert_eq!(run(&[&key], &options(&[4; 64], "preferred"), None), Err(Error::NoCredential));
}

#[test]
fn another_site_is_refused_before_any_key_is_touched() {
    let key = Key::new(Fake::default());
    let foreign = options(&[1; 32], "discouraged").replace("\"rpId\":\"discord.com\"", "\"rpId\":\"example.com\"");
    assert_eq!(run(&[&key], &foreign, None), Err(Error::Other));
    assert!(key.state().log.is_empty());
}
