pub mod a11y;
pub mod avatar;
pub mod backdrop;
pub mod bidi;
pub mod blob_mask;
pub mod code_copy;
pub mod color;
pub mod context_menu;
pub mod controls;
pub mod count_badge;
pub mod deco;
pub mod emoji_text;
pub mod focus_ring;
pub mod guild_badge;
pub mod guild_icon;
pub mod header_wash;
pub mod hover;
pub mod hover_buttons;
pub mod hover_icon;
pub mod icon;
pub mod icon_fallback;
pub mod message_controls;
pub mod modal;
pub mod nameplate;
pub mod popout_motion;
pub mod role_dot;
pub mod scrollbar;
pub mod shadow;
pub mod spinner;
pub mod squircle;
pub mod status_svg;
pub mod tag;
pub mod ticker;
pub mod toast;
pub mod tokens;
pub mod tooltip;
pub mod unsaved;
pub mod viewport;

#[cfg(all(test, any(target_os = "linux", target_os = "macos", target_os = "windows")))]
#[used]
#[cfg_attr(target_os = "linux", unsafe(link_section = ".init_array"))]
#[cfg_attr(target_os = "macos", unsafe(link_section = "__DATA,__mod_init_func"))]
#[cfg_attr(target_os = "windows", unsafe(link_section = ".CRT$XCU"))]
static ARM_BEFORE_MAIN: extern "C" fn() = {
    extern "C" fn arm_before_main() {
        phoenix_api::paths::sandbox();
        phoenix_i18n::use_test_defaults();
    }
    arm_before_main
};
