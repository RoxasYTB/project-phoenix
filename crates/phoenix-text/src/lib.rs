pub mod emoji;
pub mod emoticons;
#[rustfmt::skip]
pub mod emoji_data;
pub mod emoji_seqs;
pub mod emoji_table;
pub mod fonts;
pub mod markdown;
pub mod plaintext;
pub mod richtext;
pub mod runs;
pub mod search_highlight;
pub mod simple_embed;

#[cfg(all(test, target_os = "linux"))]
#[used]
#[unsafe(link_section = ".init_array")]
static ARM_BEFORE_MAIN: extern "C" fn() = {
    extern "C" fn arm_before_main() {
        phoenix_api::paths::sandbox();
        phoenix_i18n::use_test_defaults();
    }
    arm_before_main
};
