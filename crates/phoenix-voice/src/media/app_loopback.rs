use std::mem::ManuallyDrop;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::Duration;

use windows::Win32::Foundation::{CloseHandle, E_FAIL, HANDLE, WAIT_FAILED, WAIT_TIMEOUT};
use windows::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_EVENTCALLBACK, AUDCLNT_STREAMFLAGS_LOOPBACK,
    AUDIOCLIENT_ACTIVATION_PARAMS, AUDIOCLIENT_ACTIVATION_PARAMS_0, AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK, AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS,
    ActivateAudioInterfaceAsync, IActivateAudioInterfaceAsyncOperation, IActivateAudioInterfaceCompletionHandler, IActivateAudioInterfaceCompletionHandler_Impl,
    IAudioCaptureClient, IAudioClient, PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE, VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK, WAVE_FORMAT_PCM, WAVEFORMATEX,
};
use windows::Win32::System::Com::StructuredStorage::{PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0};
use windows::Win32::System::Com::{BLOB, COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::Win32::System::Variant::VT_BLOB;
use windows::core::{Error, HRESULT, IUnknown, Interface, Ref, Result, implement};

use super::opus::FRAME_SAMPLES;

const ACTIVATION_TIMEOUT: Duration = Duration::from_secs(3);
const BUFFER_HNS: i64 = 2_000_000;
const WAIT_MS: u32 = 100;
const CHANNELS: usize = 2;
const RATE: u32 = 48_000;

struct Com(bool);

impl Com {
    fn new() -> Self {
        // SAFETY: COM is initialised on the current thread and released by Drop on the same thread, `Capture` not being Send.
        Self(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok())
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: balances the successful CoInitializeEx made by `new` on this thread.
            unsafe { CoUninitialize() };
        }
    }
}

struct Event(HANDLE);

impl Drop for Event {
    fn drop(&mut self) {
        // SAFETY: the handle was created by CreateEventW and is closed once.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

#[implement(IActivateAudioInterfaceCompletionHandler)]
struct Activated(mpsc::Sender<Result<IUnknown>>);

impl IActivateAudioInterfaceCompletionHandler_Impl for Activated_Impl {
    fn ActivateCompleted(&self, operation: Ref<'_, IActivateAudioInterfaceAsyncOperation>) -> Result<()> {
        let result = operation.ok().and_then(|op| {
            let mut status = HRESULT::default();
            let mut interface = None;
            // SAFETY: both out pointers are valid for the duration of the call.
            unsafe { op.GetActivateResult(&mut status, &mut interface)? };
            status.ok()?;
            interface.ok_or_else(|| Error::from(E_FAIL))
        });
        let _ = self.0.send(result);
        Ok(())
    }
}

struct Request {
    params: AUDIOCLIENT_ACTIVATION_PARAMS,
    variant: ManuallyDrop<PROPVARIANT>,
}

fn request_without(pid: u32) -> *mut Request {
    let request = Box::into_raw(Box::new(Request {
        params: AUDIOCLIENT_ACTIVATION_PARAMS {
            ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
            Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
                ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS { TargetProcessId: pid, ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE },
            },
        },
        variant: ManuallyDrop::new(PROPVARIANT::default()),
    }));
    // SAFETY: `request` was just allocated and nothing else refers to it; the blob points into the same allocation.
    unsafe {
        let blob = BLOB { cbSize: size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32, pBlobData: (&raw mut (*request).params).cast() };
        (*request).variant = ManuallyDrop::new(PROPVARIANT {
            Anonymous: PROPVARIANT_0 {
                Anonymous: ManuallyDrop::new(PROPVARIANT_0_0 { vt: VT_BLOB, Anonymous: PROPVARIANT_0_0_0 { blob }, ..Default::default() }),
            },
        });
    }
    request
}

fn activate_without(pid: u32) -> Result<IAudioClient> {
    let (tx, rx) = mpsc::channel();
    let handler: IActivateAudioInterfaceCompletionHandler = Activated(tx).into();
    let request = request_without(pid);
    // SAFETY: `request` stays allocated until the completion handler has answered.
    let operation = unsafe {
        let variant = (&raw const (*request).variant).cast::<PROPVARIANT>();
        ActivateAudioInterfaceAsync(VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK, &IAudioClient::IID, Some(variant), &handler)
    };
    let answer = operation.map(|_operation| rx.recv_timeout(ACTIVATION_TIMEOUT));
    if !matches!(answer, Ok(Err(_))) {
        // SAFETY: the activation was refused or has completed, so Windows no longer reads `request`, which comes from Box::into_raw.
        drop(unsafe { Box::from_raw(request) });
    }
    answer?.map_err(|_| Error::new(E_FAIL, "audio activation timed out"))??.cast()
}

pub struct Capture {
    packets: IAudioCaptureClient,
    client: IAudioClient,
    event: Event,
    _com: Com,
}

impl Capture {
    pub fn start() -> Result<Self> {
        let com = Com::new();
        let client = activate_without(std::process::id())?;
        let align = (CHANNELS * size_of::<i16>()) as u16;
        let format = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: CHANNELS as u16,
            nSamplesPerSec: RATE,
            nAvgBytesPerSec: RATE * u32::from(align),
            nBlockAlign: align,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        let flags = AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_EVENTCALLBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM;
        // SAFETY: `format` is a complete PCM description and `event` outlives the running client, both being held by `Capture`.
        let (event, packets) = unsafe {
            client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, BUFFER_HNS, 0, &format, None)?;
            let event = Event(CreateEventW(None, false, false, None)?);
            client.SetEventHandle(event.0)?;
            let packets: IAudioCaptureClient = client.GetService()?;
            client.Start()?;
            (event, packets)
        };
        Ok(Self { packets, client, event, _com: com })
    }

    pub fn run(self, stop: &AtomicBool, on_pcm: &mut dyn FnMut(&[i16]) -> bool) -> Result<()> {
        let result = self.pump(stop, on_pcm);
        // SAFETY: the client was started by `start` and its event handle is still open.
        let _ = unsafe { self.client.Stop() };
        result
    }

    fn pump(&self, stop: &AtomicBool, on_pcm: &mut dyn FnMut(&[i16]) -> bool) -> Result<()> {
        let quiet = [0i16; FRAME_SAMPLES * CHANNELS];
        let mut silence = Vec::new();
        while !stop.load(Ordering::Relaxed) {
            // SAFETY: the event handle stays open as long as `self`.
            let waited = unsafe { WaitForSingleObject(self.event.0, WAIT_MS) };
            if waited == WAIT_FAILED {
                return Err(Error::from_thread());
            }
            let mut received = false;
            // SAFETY: each buffer is read only between GetBuffer and ReleaseBuffer, within the frame count reported by Windows.
            unsafe {
                while self.packets.GetNextPacketSize()? > 0 {
                    received = true;
                    let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0u32, 0u32);
                    self.packets.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                    let samples = frames as usize * CHANNELS;
                    let go_on = if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null() {
                        silence.resize(samples, 0);
                        on_pcm(&silence[..samples])
                    } else {
                        on_pcm(std::slice::from_raw_parts(data.cast::<i16>(), samples))
                    };
                    self.packets.ReleaseBuffer(frames)?;
                    if !go_on {
                        return Ok(());
                    }
                }
            }
            if !received && waited == WAIT_TIMEOUT && !on_pcm(&quiet) {
                break;
            }
        }
        Ok(())
    }
}
