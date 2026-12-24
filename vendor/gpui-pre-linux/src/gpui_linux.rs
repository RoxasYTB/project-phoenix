#![cfg(any(target_os = "linux", target_os = "freebsd"))]
mod linux;

pub use linux::{current_platform, linux_platform};

/// Read the compositor's DMA-BUF device before Vulkan or EGL initializes.
/// Never consume an inherited single-use Wayland connection for a probe.
#[cfg(feature = "wayland")]
pub fn wayland_compositor_vendor() -> Option<u32> {
    if std::env::var_os("WAYLAND_SOCKET").is_some()
        || std::env::var_os("WAYLAND_DISPLAY").is_none_or(|display| display.is_empty())
    {
        return None;
    }
    linux::detect_compositor_gpu().map(|hint| hint.vendor_id)
}
