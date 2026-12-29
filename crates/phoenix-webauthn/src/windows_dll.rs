use std::{ffi::c_void, mem, sync::OnceLock};

use windows_sys::Win32::{
    System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
    UI::WindowsAndMessaging::GetForegroundWindow,
};

use crate::windows::{ClientData, Guid, Options, Platform, RawAssertion};

type GetApiVersionNumber = unsafe extern "system" fn() -> u32;
type GetCancellationId = unsafe extern "system" fn(*mut Guid) -> i32;
type CancelCurrentOperation = unsafe extern "system" fn(*const Guid) -> i32;
type GetAssertion = unsafe extern "system" fn(*mut c_void, *const u16, *const ClientData, *const Options, *mut *mut RawAssertion) -> i32;
type FreeAssertion = unsafe extern "system" fn(*mut RawAssertion);

pub(crate) struct Dll {
    version: GetApiVersionNumber,
    cancellation_id: GetCancellationId,
    cancel: CancelCurrentOperation,
    get_assertion: GetAssertion,
    free: FreeAssertion,
}

fn load() -> Option<Dll> {
    let name: Vec<u16> = "webauthn.dll".encode_utf16().chain([0]).collect();
    // SAFETY: the name is nul terminated and the search is limited to System32.
    let module = unsafe { LoadLibraryExW(name.as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
    if module.is_null() {
        return None;
    }
    macro_rules! symbol {
        ($name:literal, $kind:ty) => {{
            // SAFETY: the module stays loaded for the life of the process and the name is nul terminated.
            let address = unsafe { GetProcAddress(module, concat!($name, "\0").as_ptr()) }?;
            // SAFETY: the signature is the one declared for this export in Microsoft's webauthn.h.
            unsafe { mem::transmute::<unsafe extern "system" fn() -> isize, $kind>(address) }
        }};
    }
    Some(Dll {
        version: symbol!("WebAuthNGetApiVersionNumber", GetApiVersionNumber),
        cancellation_id: symbol!("WebAuthNGetCancellationId", GetCancellationId),
        cancel: symbol!("WebAuthNCancelCurrentOperation", CancelCurrentOperation),
        get_assertion: symbol!("WebAuthNAuthenticatorGetAssertion", GetAssertion),
        free: symbol!("WebAuthNFreeAssertion", FreeAssertion),
    })
}

pub(crate) fn dll() -> Option<&'static Dll> {
    static DLL: OnceLock<Option<Dll>> = OnceLock::new();
    DLL.get_or_init(load).as_ref()
}

impl Platform for Dll {
    fn version(&self) -> u32 {
        // SAFETY: takes no argument.
        unsafe { (self.version)() }
    }

    fn cancellation_id(&self) -> Result<Guid, i32> {
        let mut id = Guid::default();
        // SAFETY: `id` is a writable GUID.
        match unsafe { (self.cancellation_id)(&mut id) } {
            status if status < 0 => Err(status),
            _ => Ok(id),
        }
    }

    fn cancel(&self, id: &Guid) {
        // SAFETY: `id` is a readable GUID.
        unsafe { (self.cancel)(id) };
    }

    unsafe fn get_assertion(&self, window: isize, rp_id: *const u16, client: *const ClientData, options: *const Options, out: *mut *mut RawAssertion) -> i32 {
        let window = match window as *mut c_void {
            // SAFETY: takes no argument.
            w if w.is_null() => unsafe { GetForegroundWindow() },
            w => w,
        };
        // SAFETY: the pointers are valid for the call, as promised by the caller.
        unsafe { (self.get_assertion)(window, rp_id, client, options, out) }
    }

    unsafe fn free(&self, assertion: *mut RawAssertion) {
        // SAFETY: allocated by this library and freed once, as promised by the caller.
        unsafe { (self.free)(assertion) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_system_library_loads_and_hands_out_a_cancellation_id() {
        let dll = dll().expect("webauthn.dll with every export");
        assert!(dll.version() >= 1);
        assert!(dll.cancellation_id().is_ok());
    }
}
