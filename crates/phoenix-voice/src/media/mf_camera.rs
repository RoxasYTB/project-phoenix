//! Camera capture through Media Foundation (Windows only), so the camera does
//! not need ffmpeg. Frames are written as tightly packed RGBA into a pipe: the
//! same byte stream the ffmpeg reader produces, so the capture loop is shared.
//!
//! Written without a Windows compiler at hand: the Windows CI job is the first
//! real build of this file.

use std::ffi::c_void;
use std::io::Write;
use std::ptr::null_mut;
use std::sync::mpsc;
use std::time::Duration;

use windows::core::PWSTR;
use windows::Win32::Foundation::E_FAIL;
use windows::Win32::Media::MediaFoundation::{
    IMFActivate, IMFAttributes, IMFMediaSource, IMFMediaType, IMFSample, IMFSourceReader,
    MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME, MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE,
    MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID, MF_MT_DEFAULT_STRIDE, MF_MT_FRAME_SIZE, MF_MT_MAJOR_TYPE,
    MF_MT_SUBTYPE, MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, MF_SOURCE_READER_FIRST_VIDEO_STREAM,
    MF_SOURCE_READERF_ENDOFSTREAM, MF_VERSION, MFCreateAttributes, MFCreateMediaType,
    MFCreateSourceReaderFromMediaSource, MFEnumDeviceSources, MFMediaType_Video, MFStartup, MFSTARTUP_FULL,
    MFVideoFormat_RGB32,
};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoTaskMemFree};

use crate::{Error, Result};

type Ready = std::result::Result<(), String>;

/// Set up COM and Media Foundation on the calling thread.
fn init_thread() -> windows::core::Result<()> {
    unsafe {
        // S_FALSE or RPC_E_CHANGED_MODE only mean COM was already set up here.
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        MFStartup(MF_VERSION, MFSTARTUP_FULL)
    }
}

/// Activation objects for every video capture device, in enumeration order.
fn enum_devices() -> windows::core::Result<Vec<IMFActivate>> {
    unsafe {
        let mut attrs: Option<IMFAttributes> = None;
        MFCreateAttributes(&mut attrs, 1)?;
        let attrs = attrs.ok_or_else(|| windows::core::Error::from(E_FAIL))?;
        attrs.SetGUID(&MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE, &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID)?;

        let mut list: *mut *mut Option<IMFActivate> = null_mut();
        let mut count = 0u32;
        // The API takes a pointer to the array pointer.
        MFEnumDeviceSources(&attrs, std::ptr::addr_of_mut!(list).cast(), &mut count)?;

        let mut out = Vec::new();
        if !list.is_null() {
            for i in 0..count as usize {
                let slot = *list.add(i);
                if !slot.is_null() {
                    // Taking the object transfers its release to us; only the array is freed below.
                    if let Some(activate) = (*slot).take() {
                        out.push(activate);
                    }
                }
            }
            CoTaskMemFree(Some(list as *const c_void));
        }
        Ok(out)
    }
}

fn friendly_name(activate: &IMFActivate) -> String {
    unsafe {
        let mut pw = PWSTR(null_mut());
        let mut len = 0u32;
        if activate.GetAllocatedString(&MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME, &mut pw, &mut len).is_err()
            || pw.0.is_null()
        {
            return String::new();
        }
        let name = String::from_utf16_lossy(std::slice::from_raw_parts(pw.0, len as usize));
        CoTaskMemFree(Some(pw.0 as *const c_void));
        name
    }
}

/// Friendly names of the video capture devices, for the camera pickers.
pub fn device_names() -> Vec<String> {
    std::thread::spawn(|| {
        if init_thread().is_err() {
            return Vec::new();
        }
        enum_devices()
            .map(|list| list.iter().map(friendly_name).filter(|n| !n.is_empty()).collect())
            .unwrap_or_default()
    })
    .join()
    .unwrap_or_default()
}

/// Start capturing from the named camera (empty name means the first one).
/// Returns a reader of RGBA frames, `width * height * 4` bytes each.
pub fn open(name: &str, width: u32, height: u32, fps: u32) -> Result<std::io::PipeReader> {
    let (reader_end, writer) = std::io::pipe().map_err(Error::Io)?;
    let (ready_tx, ready_rx) = mpsc::channel::<Ready>();
    let name = name.to_owned();
    std::thread::spawn(move || capture(name, width, height, fps, ready_tx, writer));
    match ready_rx.recv_timeout(Duration::from_secs(10)) {
        Ok(Ok(())) => Ok(reader_end),
        Ok(Err(msg)) => Err(Error::Encoder(msg)),
        Err(_) => Err(Error::Encoder("camera did not start in time".into())),
    }
}

/// Owns everything COM on its own thread: setup, then the read loop.
fn capture(name: String, width: u32, height: u32, fps: u32, ready: mpsc::Sender<Ready>, mut out: std::io::PipeWriter) {
    let (reader, stride) = match open_reader(&name, width, height) {
        Ok(v) => v,
        Err(msg) => {
            let _ = ready.send(Err(msg));
            return;
        }
    };
    let _ = ready.send(Ok(()));

    let mut frame = vec![0u8; width as usize * height as usize * 4];
    // Device rate can be higher than asked; keep one frame per interval (100 ns units).
    let min_gap = 10_000_000 / i64::from(fps.max(1));
    let mut last: Option<i64> = None;
    loop {
        let mut flags = 0u32;
        let mut time = 0i64;
        let mut sample: Option<IMFSample> = None;
        let read = unsafe {
            reader.ReadSample(
                MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32,
                0,
                None,
                Some(&mut flags as *mut u32),
                Some(&mut time as *mut i64),
                Some(&mut sample as *mut Option<IMFSample>),
            )
        };
        if read.is_err() || flags & (MF_SOURCE_READERF_ENDOFSTREAM.0 as u32) != 0 {
            break;
        }
        let Some(sample) = sample else { continue };
        if let Some(prev) = last {
            if time - prev < min_gap {
                continue;
            }
        }
        last = Some(time);
        if !to_rgba(&sample, width, height, stride, &mut frame) {
            continue;
        }
        // A broken pipe means the camera was dropped: stop capturing.
        if out.write_all(&frame).is_err() {
            break;
        }
    }
}

/// Open the device and ask for RGB32 at the target size. Returns the reader and
/// the row stride (negative means rows are stored bottom-up).
fn open_reader(name: &str, width: u32, height: u32) -> std::result::Result<(IMFSourceReader, i32), String> {
    init_thread().map_err(|e| format!("media foundation: {e}"))?;
    let devices = enum_devices().map_err(|e| format!("camera list: {e}"))?;
    let device = devices
        .into_iter()
        .find(|d| name.is_empty() || friendly_name(d) == name)
        .ok_or_else(|| format!("camera '{name}' not found"))?;

    unsafe {
        let source: IMFMediaSource = device.ActivateObject().map_err(|e| format!("camera open: {e}"))?;

        let mut attrs: Option<IMFAttributes> = None;
        MFCreateAttributes(&mut attrs, 1).map_err(|e| format!("camera attributes: {e}"))?;
        let attrs = attrs.ok_or_else(|| "camera attributes missing".to_string())?;
        // Lets the reader convert the device's native format and scale it to the request.
        attrs
            .SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1)
            .map_err(|e| format!("camera attributes: {e}"))?;
        let reader = MFCreateSourceReaderFromMediaSource(&source, &attrs).map_err(|e| format!("camera reader: {e}"))?;

        let stream = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
        let wanted: IMFMediaType = MFCreateMediaType().map_err(|e| format!("camera format: {e}"))?;
        wanted.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).map_err(|e| format!("camera format: {e}"))?;
        wanted.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32).map_err(|e| format!("camera format: {e}"))?;
        wanted
            .SetUINT64(&MF_MT_FRAME_SIZE, (u64::from(width) << 32) | u64::from(height))
            .map_err(|e| format!("camera format: {e}"))?;
        reader
            .SetCurrentMediaType(stream, None, &wanted)
            .map_err(|e| format!("camera format {width}x{height}: {e}"))?;

        let current = reader.GetCurrentMediaType(stream).map_err(|e| format!("camera format: {e}"))?;
        // RGB without an explicit stride is bottom-up in Media Foundation.
        let stride = current
            .GetUINT32(&MF_MT_DEFAULT_STRIDE)
            .map(|s| s as i32)
            .unwrap_or(-((width * 4) as i32));
        Ok((reader, stride))
    }
}

/// Copy one RGB32 sample into `out` as RGBA. Returns false when the sample is unusable.
fn to_rgba(sample: &IMFSample, width: u32, height: u32, stride: i32, out: &mut [u8]) -> bool {
    unsafe {
        let Ok(buffer) = sample.ConvertToContiguousBuffer() else { return false };
        let mut ptr: *mut u8 = null_mut();
        let mut len = 0u32;
        if buffer.Lock(&mut ptr, None, Some(&mut len)).is_err() {
            return false;
        }
        let src = std::slice::from_raw_parts(ptr, len as usize);
        let row = stride.unsigned_abs() as usize;
        let (w, h) = (width as usize, height as usize);
        let mut ok = true;
        for y in 0..h {
            let sy = if stride < 0 { h - 1 - y } else { y };
            let Some(s) = src.get(sy * row..sy * row + w * 4) else {
                ok = false;
                break;
            };
            let d = &mut out[y * w * 4..(y + 1) * w * 4];
            // RGB32 is stored B, G, R, X.
            for (dp, sp) in d.chunks_exact_mut(4).zip(s.chunks_exact(4)) {
                dp[0] = sp[2];
                dp[1] = sp[1];
                dp[2] = sp[0];
                dp[3] = 255;
            }
        }
        let _ = buffer.Unlock();
        ok
    }
}
