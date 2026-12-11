use phoenix_voice::capture_guard::{devices_allowed, forbid_devices};
use phoenix_voice::media::camera::{Camera, Input};

#[test]
fn forbidding_devices_refuses_the_camera() {
    assert!(devices_allowed());
    forbid_devices();
    assert!(!devices_allowed());
    assert!(Camera::start(Input::Device("/dev/video0".into()), 64, 64, 5, |_| {}).is_err());
    assert_eq!(Input::from_name(Some("/dev/video0")), Input::TestPattern);
}
