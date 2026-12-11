use phoenix_voice::capture_guard::{InputRoute, allow_qa_node_only, devices_allowed, forbid_devices, input_route};
use phoenix_voice::media::camera::{Camera, Input};

#[test]
fn qa_exemption_keeps_devices_camera_and_fallback_closed() {
    forbid_devices();
    allow_qa_node_only();
    assert!(!devices_allowed());
    assert_ne!(input_route(), InputRoute::Devices);
    assert!(Camera::start(Input::Device("/dev/video0".into()), 64, 64, 5, |_| {}).is_err());
    assert_eq!(Input::from_name(Some("/dev/video0")), Input::TestPattern);
}
