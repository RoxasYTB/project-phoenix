pub use phoenix_ui_kit::hover::*;
pub use phoenix_ui_kit::hover_buttons::*;

pub fn begin_frame() {
    phoenix_ui_kit::hover::set_view_kept(crate::ui::region::kept);
    phoenix_ui_kit::popout_motion::set_full_layer_open(full_layer_open);
    phoenix_ui_kit::tag::set_enabled(crate::automation::allowed);
    phoenix_ui_kit::hover::begin_frame();
    phoenix_ui_kit::deco::sweep(frame());
}

pub(crate) fn full_layer_open() -> bool {
    crate::actions::with_modal(|m| matches!(m, Some(crate::actions::Modal::ServerSettings(_) | crate::actions::Modal::ChannelSettings(_))))
}
