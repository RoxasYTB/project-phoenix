mod ctap2;
pub mod ctaphid;
#[cfg(target_os = "linux")]
mod linux;
mod pin;
mod request;
mod session;
#[cfg(test)]
mod tests;
mod u2f;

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

#[cfg(target_os = "linux")]
pub fn sign_in(options: &str, pin: Option<&str>, cancel: &AtomicBool) -> Result<String, Error> {
    let request = Request::parse(options)?;
    session::run(&request, pin, linux::discover(), cancel)
}

#[cfg(not(target_os = "linux"))]
pub fn sign_in(_options: &str, _pin: Option<&str>, _cancel: &AtomicBool) -> Result<String, Error> {
    Err(Error::Unsupported)
}

pub(crate) fn random<const N: usize>() -> Result<[u8; N], Error> {
    let mut out = [0; N];
    getrandom::fill(&mut out).map_err(|_| Error::Other)?;
    Ok(out)
}
