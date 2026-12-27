use phoenix_model::Id;

pub const DURATIONS: [(&str, Option<u32>); 6] = [
    ("menu.mute.15m", Some(900)),
    ("menu.mute.1h", Some(3600)),
    ("menu.mute.3h", Some(10800)),
    ("menu.mute.8h", Some(28800)),
    ("menu.mute.24h", Some(86400)),
    ("menu.mute.forever", None),
];

pub const FORUM_POSTS: usize = usize::MAX;

pub const MANAGE_CHANNELS: u64 = 1 << 4;
pub const MANAGE_EVENTS: u64 = 1 << 33;
pub const SERVER_SETTINGS_PERMS: u64 = (1 << 2)
    | (1 << 5)
    | (1 << 7)
    | (1 << 19)
    | (1 << 27)
    | (1 << 28)
    | (1 << 29)
    | (1 << 30)
    | (1 << 43);

pub fn guild_icon_hash(url: &str, g: Id) -> Option<String> {
    let rest = url.split_once(&format!("/icons/{}/", g.0))?.1;
    Some(rest.split(['.', '?']).next()?.to_owned()).filter(|h| !h.is_empty())
}

pub fn server_asset_link(kind: &str, g: Id, hash: &str, size: u32) -> String {
    let animated = if hash.starts_with("a_") { "&animated=true" } else { "" };
    format!("https://cdn.discordapp.com/{kind}/{}/{hash}.webp?size={size}{animated}", g.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn server_asset_links_match_the_client_cdn_format() {
        assert_eq!(server_asset_link("icons", Id(7), "abc", 1024), "https://cdn.discordapp.com/icons/7/abc.webp?size=1024");
        assert_eq!(server_asset_link("banners", Id(7), "a_f", 480), "https://cdn.discordapp.com/banners/7/a_f.webp?size=480&animated=true");
    }

    #[test]
    fn icon_hash_is_read_from_the_cdn_url() {
        assert_eq!(guild_icon_hash("https://cdn.discordapp.com/icons/7/a_ff.webp?size=96", Id(7)).as_deref(), Some("a_ff"));
        assert_eq!(guild_icon_hash("https://cdn.discordapp.com/icons/8/x.png", Id(7)), None);
    }
}
