use std::{
    collections::VecDeque,
    ffi::{CStr, c_char, c_void},
    io, ptr,
    sync::Mutex,
    time::{Duration, Instant},
};

use core_foundation_sys::{
    base::{CFRelease, CFRetain, kCFAllocatorDefault},
    dictionary::{CFDictionaryCreate, CFDictionaryRef, kCFTypeDictionaryKeyCallBacks, kCFTypeDictionaryValueCallBacks},
    number::{CFNumberCreate, kCFNumberSInt32Type},
    runloop::{CFRunLoopGetCurrent, CFRunLoopRef, CFRunLoopRunInMode, kCFRunLoopRunFinished},
    set::{CFSetGetCount, CFSetGetValues, CFSetRef},
    string::{CFStringCreateWithCString, CFStringRef, kCFStringEncodingUTF8},
};

use crate::{Devices, PACKET, Transport};

const FIDO_USAGE_PAGE: i32 = 0xf1d0;
const FIDO_USAGE: i32 = 1;
const OPTIONS_NONE: u32 = 0;
const REPORT_TYPE_OUTPUT: u32 = 1;
const SUCCESS: i32 = 0;
const NOT_PRIVILEGED: i32 = 0xe000_02c1_u32 as i32;
const NOT_PERMITTED: i32 = 0xe000_02e2_u32 as i32;
const RUN_LOOP_MODE: &CStr = c"PhoenixSecurityKey";
const IDLE: Duration = Duration::from_millis(5);

type ManagerRef = *mut c_void;
type DeviceRef = *const c_void;
type ReportCallback = unsafe extern "C" fn(*mut c_void, i32, *mut c_void, u32, u32, *mut u8, isize);

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOHIDManagerCreate(allocator: *const c_void, options: u32) -> ManagerRef;
    fn IOHIDManagerSetDeviceMatching(manager: ManagerRef, matching: CFDictionaryRef);
    fn IOHIDManagerCopyDevices(manager: ManagerRef) -> CFSetRef;
    fn IOHIDDeviceOpen(device: DeviceRef, options: u32) -> i32;
    fn IOHIDDeviceClose(device: DeviceRef, options: u32) -> i32;
    fn IOHIDDeviceSetReport(device: DeviceRef, kind: u32, id: isize, report: *const u8, len: isize) -> i32;
    fn IOHIDDeviceRegisterInputReportCallback(device: DeviceRef, report: *mut u8, len: isize, callback: Option<ReportCallback>, context: *mut c_void);
    fn IOHIDDeviceScheduleWithRunLoop(device: DeviceRef, run_loop: CFRunLoopRef, mode: CFStringRef);
    fn IOHIDDeviceUnscheduleFromRunLoop(device: DeviceRef, run_loop: CFRunLoopRef, mode: CFStringRef);
}

type Inbox = Mutex<VecDeque<[u8; PACKET]>>;

struct Hid {
    device: DeviceRef,
    run_loop: CFRunLoopRef,
    mode: CFStringRef,
    buffer: *mut [u8; PACKET],
    inbox: *mut Inbox,
}

// SAFETY: the reports are queued behind a mutex, and `read` refuses to run away from the run loop the device is scheduled on.
unsafe impl Send for Hid {}

unsafe extern "C" fn received(context: *mut c_void, result: i32, _sender: *mut c_void, _kind: u32, _id: u32, report: *mut u8, len: isize) {
    if result != SUCCESS || context.is_null() || report.is_null() || len <= 0 {
        return;
    }
    let mut packet = [0; PACKET];
    let len = (len as usize).min(PACKET);
    // SAFETY: IOKit gives `len` readable bytes, and `context` is the inbox that lives until the callback is removed.
    unsafe {
        ptr::copy_nonoverlapping(report, packet.as_mut_ptr(), len);
        if let Ok(mut queue) = (*context.cast::<Inbox>()).lock() {
            queue.push_back(packet);
        }
    }
}

fn cf_string(s: &CStr) -> CFStringRef {
    // SAFETY: `s` is nul terminated.
    unsafe { CFStringCreateWithCString(kCFAllocatorDefault, s.as_ptr().cast::<c_char>(), kCFStringEncodingUTF8) }
}

impl Hid {
    unsafe fn open(device: DeviceRef) -> Result<Self, i32> {
        // SAFETY: `device` is live, the buffer and the inbox stay allocated until `drop` has removed the callback.
        unsafe {
            let status = IOHIDDeviceOpen(device, OPTIONS_NONE);
            if status != SUCCESS {
                return Err(status);
            }
            CFRetain(device);
            let hid = Self {
                device,
                run_loop: CFRunLoopGetCurrent(),
                mode: cf_string(RUN_LOOP_MODE),
                buffer: Box::into_raw(Box::new([0; PACKET])),
                inbox: Box::into_raw(Box::default()),
            };
            IOHIDDeviceRegisterInputReportCallback(device, hid.buffer.cast(), PACKET as isize, Some(received), hid.inbox.cast());
            IOHIDDeviceScheduleWithRunLoop(device, hid.run_loop, hid.mode);
            Ok(hid)
        }
    }

    fn next(&self) -> Option<[u8; PACKET]> {
        // SAFETY: the inbox is only freed by `drop`.
        unsafe { &*self.inbox }.lock().ok()?.pop_front()
    }
}

impl Drop for Hid {
    fn drop(&mut self) {
        // SAFETY: undoes `open` in reverse order; nothing refers to the buffer or the inbox once the callback is gone.
        unsafe {
            IOHIDDeviceRegisterInputReportCallback(self.device, self.buffer.cast(), PACKET as isize, None, ptr::null_mut());
            IOHIDDeviceUnscheduleFromRunLoop(self.device, self.run_loop, self.mode);
            IOHIDDeviceClose(self.device, OPTIONS_NONE);
            CFRelease(self.device);
            CFRelease(self.mode.cast());
            drop(Box::from_raw(self.buffer));
            drop(Box::from_raw(self.inbox));
        }
    }
}

impl Transport for Hid {
    fn write(&mut self, packet: &[u8; PACKET]) -> io::Result<()> {
        // SAFETY: the device is open and `packet` is `PACKET` bytes long.
        match unsafe { IOHIDDeviceSetReport(self.device, REPORT_TYPE_OUTPUT, 0, packet.as_ptr(), PACKET as isize) } {
            SUCCESS => Ok(()),
            _ => Err(io::ErrorKind::BrokenPipe.into()),
        }
    }

    fn read(&mut self, timeout: Duration) -> io::Result<Option<[u8; PACKET]>> {
        // SAFETY: takes no argument.
        if unsafe { CFRunLoopGetCurrent() } != self.run_loop {
            return Err(io::ErrorKind::Unsupported.into());
        }
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(packet) = self.next() {
                return Ok(Some(packet));
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Ok(None);
            }
            // SAFETY: the mode string lives as long as `self`.
            if unsafe { CFRunLoopRunInMode(self.mode, left.as_secs_f64(), 1) } == kCFRunLoopRunFinished {
                std::thread::sleep(IDLE.min(left));
            }
        }
    }
}

struct Busy;

impl Transport for Busy {
    fn write(&mut self, _packet: &[u8; PACKET]) -> io::Result<()> {
        Err(io::ErrorKind::ResourceBusy.into())
    }

    fn read(&mut self, _timeout: Duration) -> io::Result<Option<[u8; PACKET]>> {
        Err(io::ErrorKind::ResourceBusy.into())
    }
}

fn matching() -> CFDictionaryRef {
    let number = |value: i32| {
        // SAFETY: `value` is a readable 32 bit integer.
        unsafe { CFNumberCreate(kCFAllocatorDefault, kCFNumberSInt32Type, ptr::from_ref(&value).cast()) }
    };
    let keys: [*const c_void; 2] = [cf_string(c"DeviceUsagePage").cast(), cf_string(c"DeviceUsage").cast()];
    let values: [*const c_void; 2] = [number(FIDO_USAGE_PAGE).cast(), number(FIDO_USAGE).cast()];
    // SAFETY: two live keys and values; the dictionary retains them, so ours are released afterwards.
    unsafe {
        let dictionary = CFDictionaryCreate(
            kCFAllocatorDefault,
            keys.as_ptr().cast_mut(),
            values.as_ptr().cast_mut(),
            2,
            &kCFTypeDictionaryKeyCallBacks,
            &kCFTypeDictionaryValueCallBacks,
        );
        keys.iter().chain(&values).for_each(|&item| CFRelease(item));
        dictionary
    }
}

pub(crate) fn discover() -> Devices {
    let mut devices = Devices { transports: Vec::new(), denied: false };
    // SAFETY: every object is checked before use and released once; the set keeps the devices alive while they are opened.
    unsafe {
        let manager = IOHIDManagerCreate(kCFAllocatorDefault.cast(), OPTIONS_NONE);
        if manager.is_null() {
            return devices;
        }
        let filter = matching();
        IOHIDManagerSetDeviceMatching(manager, filter);
        CFRelease(filter.cast());
        let found = IOHIDManagerCopyDevices(manager);
        if !found.is_null() {
            let mut list = vec![ptr::null::<c_void>(); CFSetGetCount(found) as usize];
            CFSetGetValues(found, list.as_mut_ptr());
            for device in list {
                match Hid::open(device) {
                    Ok(hid) => devices.transports.push(Box::new(hid)),
                    Err(NOT_PERMITTED | NOT_PRIVILEGED) => devices.denied = true,
                    Err(_) => devices.transports.push(Box::new(Busy)),
                }
            }
            CFRelease(found.cast());
        }
        CFRelease(manager.cast_const());
    }
    devices
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discovery_runs_against_the_real_iokit() {
        assert!(!matching().is_null());
        drop(discover());
        drop(discover());
    }
}
