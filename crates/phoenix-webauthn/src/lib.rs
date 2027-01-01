mod ctap2;
pub mod ctaphid;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
mod pin;
mod request;
mod session;
#[cfg(test)]
mod tests;
mod u2f;
#[cfg(any(windows, test))]
mod windows;
#[cfg(windows)]
mod windows_dll;

use std::sync::atomic::AtomicBool;

pub use ctaphid::{PACKET, Transport};
pub use request::Request;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Unsupported,
    NoDevice,
    NoAnswer,
    NoAccess,
    NoCredential,
    PinRequired(Option<u8>),
    PinNotSet,
    PinInvalid(u8),
    PinBlocked,
    PinUnplug,
    Timeout,
    Cancelled,
    Other,
}

pub struct Devices {
    pub transports: Vec<Box<dyn Transport>>,
    pub denied: bool,
}

pub fn assert(options: &str, pin: Option<&str>, devices: Devices, cancel: &AtomicBool) -> Result<String, Error> {
    session::run(&Request::parse(options)?, pin, devices, cancel)
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
pub fn sign_in(options: &str, pin: Option<&str>, _window: Option<isize>, cancel: &AtomicBool) -> Result<String, Error> {
    let request = Request::parse(options)?;
    #[cfg(target_os = "linux")]
    let devices = linux::discover();
    #[cfg(target_os = "macos")]
    let devices = macos::discover();
    session::run(&request, pin, devices, cancel)
}

#[cfg(windows)]
pub fn sign_in(options: &str, _pin: Option<&str>, window: Option<isize>, cancel: &AtomicBool) -> Result<String, Error> {
    let request = Request::parse(options)?;
    let platform = windows_dll::dll().ok_or(Error::Unsupported)?;
    windows::assert(platform, &request, window.unwrap_or_default(), cancel)
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
pub fn sign_in(_options: &str, _pin: Option<&str>, _window: Option<isize>, _cancel: &AtomicBool) -> Result<String, Error> {
    Err(Error::Unsupported)
}

pub(crate) fn random<const N: usize>() -> Result<[u8; N], Error> {
    let mut out = [0; N];
    getrandom::fill(&mut out).map_err(|_| Error::Other)?;
    Ok(out)
}
