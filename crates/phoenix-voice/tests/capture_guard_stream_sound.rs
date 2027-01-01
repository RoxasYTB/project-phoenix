#![cfg(all(target_os = "linux", feature = "audio"))]

use phoenix_voice::capture_guard::forbid_devices;
use phoenix_voice::media::soundshare::{Soundshare, Source};

#[test]
fn forbidding_devices_leaves_the_stream_without_system_sound() {
    forbid_devices();
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let _share = Soundshare::start(Source::Monitor, tx).expect("stream sound");
    assert!(rx.blocking_recv().is_none(), "a capture was attempted");
}
