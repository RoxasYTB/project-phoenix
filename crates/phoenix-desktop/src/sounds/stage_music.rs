use std::sync::atomic::{AtomicBool, Ordering};

static MUTED: AtomicBool = AtomicBool::new(false);
static PLAY: AtomicBool = AtomicBool::new(false);

pub const NAME: &str = "stage_waiting";

pub const VOLUME: f32 = 0.25;

pub fn is_muted() -> bool {
    MUTED.load(Ordering::Relaxed)
}

pub fn should_play() -> bool {
    PLAY.load(Ordering::Relaxed)
}

pub fn set_muted(muted: bool) {
    MUTED.store(muted, Ordering::Relaxed);
    PLAY.store(false, Ordering::Relaxed);
}

pub fn set_play(play: bool) {
    PLAY.store(play, Ordering::Relaxed);
}

pub fn on_channel_select() {
    PLAY.store(false, Ordering::Relaxed);
}

pub fn auto(connected: bool, live: bool, speaking: bool) -> bool {
    connected && !live && !speaking
}

pub fn wanted(stage: bool, deaf: bool, live: bool, speaking: bool) -> bool {
    if !stage || deaf {
        return false;
    }
    if should_play() {
        return true;
    }
    !live && !is_muted() && !speaking
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stage_music_follows_the_client_store() {
        set_muted(false);
        assert!(wanted(true, false, false, false));
        assert!(!wanted(true, false, false, true), "someone is speaking");
        assert!(!wanted(true, false, true, false), "the stage is live");
        assert!(!wanted(true, true, false, false), "deafened");
        assert!(!wanted(false, false, false, false));
        set_muted(true);
        assert!(!wanted(true, false, false, false));
        set_play(true);
        assert!(wanted(true, false, true, true), "played by hand");
        on_channel_select();
        assert!(!wanted(true, false, true, false));
        set_muted(false);
        assert!(auto(true, false, false));
        assert!(!auto(true, true, false));
    }
}
