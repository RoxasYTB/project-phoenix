use std::sync::atomic::{AtomicBool, Ordering};

static FORBIDDEN: AtomicBool = AtomicBool::new(false);
static QA_NODE_ONLY: AtomicBool = AtomicBool::new(false);
static FAKE_VIDEO: AtomicBool = AtomicBool::new(false);

pub const QA_REAL_ENV: &str = "PHX_QA_REAL";
pub const QA_NODE_ENV: &str = "PHX_QA_CAPTURE_NODE";
pub const REAL_CAMERA_ENV: &str = "PHX_ALLOW_REAL_CAMERA";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputRoute {
    Denied,
    QaNodeOnly,
    Devices,
}

pub fn forbid_devices() {
    FORBIDDEN.store(true, Ordering::SeqCst);
}

pub fn allow_qa_node_only() {
    QA_NODE_ONLY.store(true, Ordering::SeqCst);
}

pub fn devices_allowed() -> bool {
    !FORBIDDEN.load(Ordering::SeqCst)
}

pub fn fake_video_only() {
    FAKE_VIDEO.store(true, Ordering::SeqCst);
}

pub fn video_is_fake(forbidden: bool, fake_only: bool, real_allowed: bool) -> bool {
    forbidden || (fake_only && !real_allowed)
}

pub fn fake_video() -> bool {
    video_is_fake(FORBIDDEN.load(Ordering::SeqCst), FAKE_VIDEO.load(Ordering::SeqCst), std::env::var_os(REAL_CAMERA_ENV).is_some_and(|v| v == "1"))
}

pub fn route(forbidden: bool, qa_exempt: bool, present: impl Fn(&str) -> bool) -> InputRoute {
    if !forbidden {
        return InputRoute::Devices;
    }
    if qa_exempt && present(QA_REAL_ENV) && present(QA_NODE_ENV) {
        return InputRoute::QaNodeOnly;
    }
    InputRoute::Denied
}

pub fn input_route() -> InputRoute {
    route(FORBIDDEN.load(Ordering::SeqCst), QA_NODE_ONLY.load(Ordering::SeqCst), |k| std::env::var_os(k).is_some_and(|v| !v.is_empty()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env<'a>(keys: &'a [&'a str]) -> impl Fn(&str) -> bool + 'a {
        move |k| keys.contains(&k)
    }

    #[test]
    fn exemption_never_reopens_devices() {
        let r = route(true, true, env(&[QA_REAL_ENV, QA_NODE_ENV]));
        assert_eq!(r, InputRoute::QaNodeOnly);
        assert_ne!(r, InputRoute::Devices);
    }

    #[test]
    fn without_the_node_everything_stays_denied() {
        assert_eq!(route(true, true, env(&[QA_REAL_ENV])), InputRoute::Denied);
        assert_eq!(route(true, true, env(&[])), InputRoute::Denied);
    }

    #[test]
    fn without_qa_real_the_node_is_denied() {
        assert_eq!(route(true, true, env(&[QA_NODE_ENV])), InputRoute::Denied);
    }

    #[test]
    fn without_the_exemption_the_node_is_denied() {
        assert_eq!(route(true, false, env(&[QA_REAL_ENV, QA_NODE_ENV])), InputRoute::Denied);
    }

    #[test]
    fn fake_video_needs_the_explicit_opt_in() {
        assert!(video_is_fake(false, true, false));
        assert!(!video_is_fake(false, true, true));
        assert!(video_is_fake(true, false, true));
        assert!(!video_is_fake(false, false, false));
    }

    #[test]
    fn unforbidden_sessions_keep_devices() {
        assert_eq!(route(false, false, env(&[])), InputRoute::Devices);
    }
}
