use std::{
    ffi::c_void,
    ptr,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::Duration,
};

use crate::{
    Error,
    request::{Assertion, Request, Verification},
};

const NTE_NOT_FOUND: i32 = 0x8009_0011_u32 as i32;
const NTE_DEVICE_NOT_FOUND: i32 = 0x8009_0035_u32 as i32;
const NTE_USER_CANCELLED: i32 = 0x8009_0036_u32 as i32;
const HRESULT_CANCELLED: i32 = 0x8007_04c7_u32 as i32;
const HRESULT_TIMEOUT: i32 = 0x8007_05b4_u32 as i32;
const OPTIONS_VERSION: u32 = 4;
const TRANSPORT_INTERNAL: u32 = 0x10;
const CANCEL_POLL: Duration = Duration::from_millis(50);

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(crate) struct Guid {
    pub data1: u32,
    pub data2: u16,
    pub data3: u16,
    pub data4: [u8; 8],
}

#[repr(C)]
pub(crate) struct ClientData {
    pub version: u32,
    pub json_len: u32,
    pub json: *const u8,
    pub hash_algorithm: *const u16,
}

#[repr(C)]
pub(crate) struct Credential {
    pub version: u32,
    pub id_len: u32,
    pub id: *const u8,
    pub kind: *const u16,
}

#[repr(C)]
pub(crate) struct Credentials {
    pub count: u32,
    pub items: *const Credential,
}

#[repr(C)]
pub(crate) struct Extensions {
    pub count: u32,
    pub items: *const c_void,
}

#[repr(C)]
pub(crate) struct Options {
    pub version: u32,
    pub timeout_ms: u32,
    pub credentials: Credentials,
    pub extensions: Extensions,
    pub attachment: u32,
    pub user_verification: u32,
    pub flags: u32,
    pub u2f_app_id: *const u16,
    pub u2f_app_id_used: *mut i32,
    pub cancellation_id: *const Guid,
    pub allow_list: *const c_void,
}

#[repr(C)]
pub(crate) struct RawAssertion {
    pub version: u32,
    pub authenticator_data_len: u32,
    pub authenticator_data: *const u8,
    pub signature_len: u32,
    pub signature: *const u8,
    pub credential: Credential,
    pub user_id_len: u32,
    pub user_id: *const u8,
    pub extensions: Extensions,
    pub large_blob_len: u32,
    pub large_blob: *const u8,
    pub large_blob_status: u32,
    pub hmac_secret: *const c_void,
    pub used_transport: u32,
}

pub(crate) trait Platform: Sync {
    fn version(&self) -> u32;
    fn cancellation_id(&self) -> Result<Guid, i32>;
    fn cancel(&self, id: &Guid);
    unsafe fn get_assertion(&self, window: isize, rp_id: *const u16, client: *const ClientData, options: *const Options, out: *mut *mut RawAssertion) -> i32;
    unsafe fn free(&self, assertion: *mut RawAssertion);
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn failure(hr: i32) -> Error {
    match hr {
        NTE_USER_CANCELLED | HRESULT_CANCELLED => Error::Cancelled,
        HRESULT_TIMEOUT => Error::Timeout,
        NTE_NOT_FOUND => Error::NoCredential,
        NTE_DEVICE_NOT_FOUND => Error::NoDevice,
        _ => Error::Other,
    }
}

unsafe fn copy(data: *const u8, len: u32) -> Vec<u8> {
    if data.is_null() {
        return Vec::new();
    }
    // SAFETY: non null and `len` bytes long, as promised by the caller.
    unsafe { std::slice::from_raw_parts(data, len as usize) }.to_vec()
}

unsafe fn read(raw: *const RawAssertion) -> Result<Assertion, Error> {
    // SAFETY: these fields exist in every version of the structure; `used_transport` is only read from version 4.
    unsafe {
        let version = ptr::addr_of!((*raw).version).read();
        if version < 1 {
            return Err(Error::Other);
        }
        let credential = copy(ptr::addr_of!((*raw).credential.id).read(), ptr::addr_of!((*raw).credential.id_len).read());
        let authenticator_data = copy(ptr::addr_of!((*raw).authenticator_data).read(), ptr::addr_of!((*raw).authenticator_data_len).read());
        let signature = copy(ptr::addr_of!((*raw).signature).read(), ptr::addr_of!((*raw).signature_len).read());
        let user = copy(ptr::addr_of!((*raw).user_id).read(), ptr::addr_of!((*raw).user_id_len).read());
        let internal = version >= 4 && ptr::addr_of!((*raw).used_transport).read() & TRANSPORT_INTERNAL != 0;
        if credential.is_empty() || signature.is_empty() {
            return Err(Error::Other);
        }
        Ok(Assertion {
            credential,
            authenticator_data,
            signature,
            user_handle: (!user.is_empty()).then_some(user),
            attachment: if internal { "platform" } else { "cross-platform" },
        })
    }
}

pub(crate) fn assert(platform: &dyn Platform, request: &Request, window: isize, cancel: &AtomicBool) -> Result<String, Error> {
    if platform.version() < 1 {
        return Err(Error::Unsupported);
    }
    let id = platform.cancellation_id().map_err(failure)?;
    let rp_id = wide(crate::request::RP_ID);
    let hash_algorithm = wide("SHA-256");
    let public_key = wide("public-key");
    let json = request.client_data_json();
    let client = ClientData { version: 1, json_len: json.len() as u32, json: json.as_ptr(), hash_algorithm: hash_algorithm.as_ptr() };
    let allow: Vec<Credential> =
        request.allow.iter().map(|c| Credential { version: 1, id_len: c.len() as u32, id: c.as_ptr(), kind: public_key.as_ptr() }).collect();
    let options = Options {
        version: OPTIONS_VERSION,
        timeout_ms: request.timeout.as_millis() as u32,
        credentials: Credentials { count: allow.len() as u32, items: allow.as_ptr() },
        extensions: Extensions { count: 0, items: ptr::null() },
        attachment: 0,
        user_verification: match request.verification {
            Verification::Required => 1,
            Verification::Preferred => 2,
            Verification::Discouraged => 3,
        },
        flags: 0,
        u2f_app_id: ptr::null(),
        u2f_app_id_used: ptr::null_mut(),
        cancellation_id: &id,
        allow_list: ptr::null(),
    };
    if cancel.load(Ordering::SeqCst) {
        return Err(Error::Cancelled);
    }
    let mut raw = ptr::null_mut();
    let done = AtomicBool::new(false);
    let status = thread::scope(|scope| {
        scope.spawn(|| {
            while !done.load(Ordering::SeqCst) {
                if cancel.load(Ordering::SeqCst) {
                    platform.cancel(&id);
                }
                thread::park_timeout(CANCEL_POLL);
            }
        });
        // SAFETY: the client data, the options and everything they point to outlive this call.
        let status = unsafe { platform.get_assertion(window, rp_id.as_ptr(), &client, &options, &mut raw) };
        done.store(true, Ordering::SeqCst);
        status
    });
    let assertion = match raw.is_null() {
        true => Err(Error::Other),
        false => {
            // SAFETY: returned by the platform just above, read once and then freed once.
            unsafe {
                let assertion = read(raw);
                platform.free(raw);
                assertion
            }
        }
    };
    if cancel.load(Ordering::SeqCst) {
        return Err(Error::Cancelled);
    }
    if status < 0 {
        return Err(failure(status));
    }
    assertion?.code(request)
}

#[cfg(test)]
mod tests {
    use std::sync::{
        Mutex,
        atomic::{AtomicU32, AtomicUsize},
    };

    use super::*;

    const OPTIONS: &str = r#"{"publicKey":{"challenge":"AQID","rpId":"discord.com","userVerification":"required","timeout":30000,"allowCredentials":[{"type":"public-key","id":"CQkJ"}]}}"#;

    #[derive(Default)]
    struct Fake {
        api: u32,
        assertion_version: u32,
        transport: u32,
        status: i32,
        wait_for_cancel: bool,
        cancelled: AtomicU32,
        freed: AtomicUsize,
        seen: Mutex<Vec<String>>,
    }

    impl Fake {
        fn new() -> Self {
            Self { api: 7, assertion_version: 6, transport: 1, ..Self::default() }
        }
    }

    #[repr(C)]
    struct Owned {
        raw: RawAssertion,
        data: Vec<u8>,
    }

    unsafe fn text(mut p: *const u16) -> String {
        let mut out = Vec::new();
        // SAFETY: nul terminated, as built by `wide`.
        unsafe {
            while *p != 0 {
                out.push(*p);
                p = p.add(1);
            }
        }
        String::from_utf16(&out).unwrap()
    }

    impl Platform for Fake {
        fn version(&self) -> u32 {
            self.api
        }

        fn cancellation_id(&self) -> Result<Guid, i32> {
            Ok(Guid { data1: 7, ..Guid::default() })
        }

        fn cancel(&self, id: &Guid) {
            self.cancelled.store(id.data1, Ordering::SeqCst);
        }

        unsafe fn get_assertion(&self, window: isize, rp_id: *const u16, client: *const ClientData, options: *const Options, out: *mut *mut RawAssertion) -> i32 {
            // SAFETY: the caller keeps the arguments alive for the whole call.
            unsafe {
                let (client, options) = (&*client, &*options);
                let id = std::slice::from_raw_parts(options.credentials.items, options.credentials.count as usize);
                *self.seen.lock().unwrap() = vec![
                    window.to_string(),
                    text(rp_id),
                    String::from_utf8(copy(client.json, client.json_len)).unwrap(),
                    text(client.hash_algorithm),
                    format!("{} {} {}", options.version, options.timeout_ms, options.user_verification),
                    format!("{:?} {}", copy(id[0].id, id[0].id_len), text(id[0].kind)),
                    (*options.cancellation_id).data1.to_string(),
                ];
                while self.wait_for_cancel && self.cancelled.load(Ordering::SeqCst) == 0 {
                    thread::sleep(Duration::from_millis(5));
                }
                if self.status < 0 || self.wait_for_cancel {
                    return if self.wait_for_cancel { NTE_USER_CANCELLED } else { self.status };
                }
                let mut data = crate::request::rp_id_hash().to_vec();
                data.extend([1, 0, 0, 0, 2]);
                let mut owned = Box::new(Owned { raw: mem_zeroed(), data });
                let p = owned.data.as_ptr();
                owned.raw.version = self.assertion_version;
                owned.raw.authenticator_data = p;
                owned.raw.authenticator_data_len = owned.data.len() as u32;
                owned.raw.signature = p;
                owned.raw.signature_len = 4;
                owned.raw.credential.id = id[0].id;
                owned.raw.credential.id_len = id[0].id_len;
                owned.raw.used_transport = self.transport;
                *out = Box::into_raw(owned).cast();
                0
            }
        }

        unsafe fn free(&self, assertion: *mut RawAssertion) {
            self.freed.fetch_add(1, Ordering::SeqCst);
            // SAFETY: allocated as `Owned`, whose first field is the assertion.
            drop(unsafe { Box::from_raw(assertion.cast::<Owned>()) });
        }
    }

    fn mem_zeroed() -> RawAssertion {
        // SAFETY: integers and raw pointers only, all valid when zeroed.
        unsafe { std::mem::zeroed() }
    }

    fn run(fake: &Fake, cancel: &AtomicBool) -> Result<String, Error> {
        assert(fake, &Request::parse(OPTIONS).unwrap(), 42, cancel)
    }

    #[test]
    fn the_challenge_reaches_windows_and_the_answer_comes_back() {
        let fake = Fake::new();
        let code: serde_json::Value = serde_json::from_str(&run(&fake, &AtomicBool::new(false)).unwrap()).unwrap();
        assert_eq!(code["id"], "CQkJ");
        assert_eq!(code["authenticatorAttachment"], "cross-platform");
        assert_eq!(code["response"].get("userHandle"), None);
        assert_eq!(fake.freed.load(Ordering::SeqCst), 1);
        assert_eq!(
            *fake.seen.lock().unwrap(),
            [
                "42",
                "discord.com",
                r#"{"type":"webauthn.get","challenge":"AQID","origin":"https://discord.com","crossOrigin":false}"#,
                "SHA-256",
                "4 30000 1",
                "[9, 9, 9] public-key",
                "7",
            ]
        );
    }

    #[test]
    fn the_transport_is_only_read_from_assertion_version_four() {
        for (version, expected) in [(3, "cross-platform"), (4, "platform")] {
            let fake = Fake { assertion_version: version, transport: TRANSPORT_INTERNAL, ..Fake::new() };
            assert!(run(&fake, &AtomicBool::new(false)).unwrap().contains(expected));
        }
    }

    #[test]
    fn windows_errors_become_explained_failures() {
        for (status, error) in [
            (NTE_USER_CANCELLED, Error::Cancelled),
            (HRESULT_CANCELLED, Error::Cancelled),
            (HRESULT_TIMEOUT, Error::Timeout),
            (NTE_NOT_FOUND, Error::NoCredential),
            (NTE_DEVICE_NOT_FOUND, Error::NoDevice),
            (-1, Error::Other),
        ] {
            assert_eq!(run(&Fake { status, ..Fake::new() }, &AtomicBool::new(false)), Err(error));
        }
        assert_eq!(run(&Fake { api: 0, ..Fake::new() }, &AtomicBool::new(false)), Err(Error::Unsupported));
    }

    #[cfg(target_pointer_width = "64")]
    #[test]
    fn the_structures_are_laid_out_as_in_webauthn_h() {
        use std::mem::{offset_of, size_of};
        assert_eq!(offset_of!(Options, credentials), 8);
        assert_eq!(offset_of!(Options, attachment), 40);
        assert_eq!(offset_of!(Options, cancellation_id), 72);
        assert_eq!(offset_of!(Options, allow_list), 80);
        assert_eq!(size_of::<Options>(), 88);
        assert_eq!(offset_of!(RawAssertion, credential), 32);
        assert_eq!(offset_of!(RawAssertion, user_id), 64);
        assert_eq!(offset_of!(RawAssertion, used_transport), 120);
        assert_eq!(offset_of!(ClientData, hash_algorithm), 16);
        assert_eq!(offset_of!(Credential, kind), 16);
    }

    #[test]
    fn cancelling_reaches_the_running_operation() {
        let fake = Fake { wait_for_cancel: true, ..Fake::new() };
        let cancel = AtomicBool::new(false);
        thread::scope(|scope| {
            scope.spawn(|| {
                thread::sleep(Duration::from_millis(100));
                cancel.store(true, Ordering::SeqCst);
            });
            assert_eq!(run(&fake, &cancel), Err(Error::Cancelled));
        });
        assert_eq!(fake.cancelled.load(Ordering::SeqCst), 7);
    }
}
