mod app_events;
mod chat_list;
mod input_qa;
mod popout;
mod settings_fx;

#[cfg(target_os = "linux")]
#[used]
#[unsafe(link_section = ".init_array")]
static ARM_BEFORE_MAIN: extern "C" fn() = {
    extern "C" fn arm_before_main() {
        phoenix_api::paths::sandbox();
        phoenix_app::i18n::use_test_defaults();
        phoenix_app::history_ui::use_inline_layout();
    }
    arm_before_main
};
