pub mod app_directory;
pub mod bio;
pub mod board;
pub mod bot;
pub mod card;
pub mod collectible_picker;
pub mod dm_panel;
pub mod dm_view;
pub mod edit_menus;
pub mod editor;
pub mod editor_flow;
pub mod editor_view;
pub mod fade_image;
pub mod fx;
pub mod game_draft;
pub mod games;
pub mod header;
pub mod note;
pub mod parts;
pub mod profile_view;
pub mod widgets;
pub mod profile_bg;
pub mod role_picker;
pub mod roles;
pub mod sections;
pub mod status_picker;
pub mod status_view;
pub mod store_front;
pub mod toolbar;
pub mod voice;

pub fn tk(i: usize) -> gpui::Hsla {
    phoenix_theme::c(phoenix_theme::tok(i))
}

pub async fn fetch_bytes(http: std::sync::Arc<dyn gpui::http_client::HttpClient>, url: &str) -> Option<Vec<u8>> {
    use futures::AsyncReadExt;
    let mut resp = http.get(url, Default::default(), true).await.ok()?;
    let mut bytes = Vec::new();
    resp.body_mut().read_to_end(&mut bytes).await.ok()?;
    Some(bytes)
}

#[cfg(all(test, any(target_os = "linux", target_os = "macos", target_os = "windows")))]
#[used]
#[cfg_attr(target_os = "linux", unsafe(link_section = ".init_array"))]
#[cfg_attr(target_os = "macos", unsafe(link_section = "__DATA,__mod_init_func"))]
#[cfg_attr(target_os = "windows", unsafe(link_section = ".CRT$XCU"))]
static ARM_BEFORE_MAIN: extern "C" fn() = {
    extern "C" fn arm_before_main() {
        phoenix_i18n::use_test_defaults();
    }
    arm_before_main
};
