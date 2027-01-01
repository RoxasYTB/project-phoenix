pub mod rail_dnd;
pub mod channel_dnd;
pub use phoenix_ui_kit::guild_badge;
pub mod rail;
pub mod channel_list;
pub mod sidebar_resize;
pub mod favorites;
pub mod favorites_view;
pub mod favorites_ops;
pub mod user_panel;
pub mod voice_dnd;
pub mod header_menu;
pub mod a11y;
pub mod rail_host;
pub mod rail_model;
pub mod rail_view;
pub mod server_header;
pub mod dm_list;
pub mod sidebar_rows;
pub mod channel_row;
pub mod thread_more;
pub mod channel_row_parts;
pub mod switcher;
pub mod switcher_rank;
pub mod sidebar_view;
pub mod switcher_view;
pub mod sidebar_list;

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
