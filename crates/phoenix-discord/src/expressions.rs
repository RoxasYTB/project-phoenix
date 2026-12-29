use std::{sync::Arc, time::Duration};

use gpui::SharedString;
use phoenix_api::rest::search::{
    Gif, GifFormat, GifTrending, HasFilter, SearchOutcome, SearchQuery, SearchSort, Sticker,
};

use super::{Inner, Session, api_err, convert, sf};
use phoenix_backend::backend::AppEvent;
use phoenix_backend::backend::BackendError;
use phoenix_media::StickerFormat;
use phoenix_model::Id;
use phoenix_backend::types::pickers::GifCategoryTile;
use phoenix_backend::types::pickers::GifHome;
use phoenix_backend::types::pickers::GifItem;
use phoenix_backend::types::pickers::GuildEmoji;
use phoenix_backend::types::pickers::StickerData;
use phoenix_backend::types::pickers::StickerPackData;
use phoenix_backend::types::search::SearchPage;
use phoenix_backend::types::search::SearchRequest;
use phoenix_backend::types::search::SortOrder;

pub(super) fn guild_emojis(s: &Session, guild: Id) -> Vec<GuildEmoji> {
    let Some(g) = s.cache.guild(sf(guild)) else { return Vec::new() };
    let my_roles = s.cache.current_user().and_then(|u| s.cache.member(sf(guild), u.id)).map(|m| m.roles.clone());
    g.emojis
        .iter()
        .filter(|e| usable(&e.roles, my_roles.as_deref()))
        .filter_map(|e| {
            Some(GuildEmoji {
                id: convert::id(e.id?),
                name: e.name.clone()?.into(),
                animated: e.animated,
                guild,
                available: e.available,
            })
        })
        .collect()
}

fn usable<R: PartialEq>(required: &[R], mine: Option<&[R]>) -> bool {
    required.is_empty() || mine.is_some_and(|m| m.iter().any(|r| required.contains(r)))
}

fn sticker_format(n: u8) -> StickerFormat {
    match n {
        2 => StickerFormat::Apng,
        3 => StickerFormat::Lottie,
        4 => StickerFormat::Gif,
        _ => StickerFormat::Png,
    }
}

fn sticker(st: &Sticker) -> StickerData {
    StickerData {
        id: convert::id(st.id),
        name: st.name.clone().into(),
        description: st.description.clone().unwrap_or_default().into(),
        tags: st.tags.clone().into(),
        format: sticker_format(st.format_type),
        guild: st.guild_id.map(convert::id),
    }
}

pub(super) fn guild_stickers(s: &Session, guild: Id) -> Vec<StickerData> {
    let Some(g) = s.cache.guild(sf(guild)) else { return Vec::new() };
    g.stickers
        .iter()
        .filter_map(|v| serde_json::from_value::<Sticker>(v.clone()).ok())
        .filter(|st| st.available)
        .map(|st| sticker(&st))
        .collect()
}

pub(super) async fn sticker_packs(s: Arc<Session>) -> Result<Vec<StickerPackData>, BackendError> {
    let locale = s.rest.properties().system_locale.clone();
    let packs = s.rest.get_sticker_packs(&locale).await.map_err(api_err)?;
    Ok(packs
        .iter()
        .map(|p| StickerPackData {
            id: convert::id(p.id),
            name: p.name.clone().into(),
            stickers: p.stickers.iter().map(sticker).collect(),
        })
        .collect())
}

fn is_video(url: &str) -> bool {
    let path = url.split(['?', '#']).next().unwrap_or(url).to_ascii_lowercase();
    path.ends_with(".mp4") || path.ends_with(".webm")
}

fn gif_media(src: &str, gif_src: &str) -> SharedString {
    if phoenix_media::is_animated(src) {
        src.to_owned().into()
    } else if !gif_src.is_empty() {
        gif_src.to_owned().into()
    } else {
        phoenix_media::gifv_animated(src, 200.).unwrap_or_else(|| src.to_owned().into())
    }
}

fn gif_image(media: &SharedString, still: &str) -> SharedString {
    if is_video(media) { still.to_owned().into() } else { media.clone() }
}

fn gif(g: &Gif) -> GifItem {
    let media = gif_media(&g.src, &g.gif_src);
    let preview = gif_image(&media, &g.preview);
    GifItem { url: g.url.clone().into(), preview, media, width: g.width, height: g.height }
}

const PREVIEW: GifFormat = GifFormat::TinyGif;

pub(super) async fn gif_trending(s: Arc<Session>) -> Result<GifHome, BackendError> {
    let locale = s.rest.properties().system_locale.clone();
    let t = s.rest.gif_trending(&locale, PREVIEW).await.map_err(api_err)?;
    Ok(gif_home(&t))
}

fn gif_home(t: &GifTrending) -> GifHome {
    GifHome {
        trending_preview: t.gifs.first().map(|g| gif(g).preview),
        categories: t
            .categories
            .iter()
            .map(|c| GifCategoryTile { name: c.name.clone().into(), preview: gif_image(&gif_media(&c.src, ""), "") })
            .collect(),
    }
}

pub(super) async fn frecency(s: Arc<Session>) -> Result<phoenix_backend::types::pickers::Frecency, BackendError> {
    let (f, order) = s.rest.get_frecency_settings_ordered().await.map_err(api_err)?;
    let now = chrono::Utc::now().timestamp_millis();
    Ok(phoenix_backend::types::pickers::Frecency {
        emojis: f.emojis_ranked_at(&order, now).into_iter().map(Into::into).collect(),
        reactions: f.reactions_ranked_at(&order, now).into_iter().map(Into::into).collect(),
        favorite_emojis: f.favorite_emoji_keys().into_iter().map(Into::into).collect(),
        favorite_stickers: f.favorite_sticker_ids(),
        stickers: f.stickers_ranked_at(&order, now).into_iter().map(Id).collect(),
        favorite_gifs: f
            .favorite_gifs()
            .into_iter()
            .map(|(url, g)| GifItem { url: url.into(), preview: phoenix_api::rest::frecency::favorite_gif_preview(&g.src).into(), media: g.src.clone().into(), width: g.width, height: g.height })
            .collect(),
        applications: f.applications_ranked(),
        favorite_sounds: f.favorite_sounds(),
        played_sounds: f.played_sounds_ranked(),
        commands: f.commands_ranked_at(&order, now),
        places: f.places_at(now),
    })
}

pub(super) async fn gif_trending_gifs(s: Arc<Session>) -> Result<Vec<GifItem>, BackendError> {
    let locale = s.rest.properties().system_locale.clone();
    Ok(s.rest.gif_trending_gifs(&locale, PREVIEW).await.map_err(api_err)?.iter().map(gif).collect())
}

pub(super) async fn gif_search(s: Arc<Session>, q: String) -> Result<Vec<GifItem>, BackendError> {
    let locale = s.rest.properties().system_locale.clone();
    Ok(s.rest.gif_search(&q, &locale, PREVIEW).await.map_err(api_err)?.iter().map(gif).collect())
}

pub(super) async fn send_sticker(s: Arc<Session>, channel: Id, sticker: Id) -> Result<(), BackendError> {
    let msg = phoenix_api::rest::CreateMessage { sticker_ids: vec![sf(sticker)], ..Default::default() };
    s.rest.send_message(sf(channel), msg).await.map_err(api_err)?;
    Ok(())
}

pub(super) async fn greet(s: Arc<Session>, channel: Id, guild: Option<Id>, msg: Id, sticker: Id) -> Result<(), BackendError> {
    s.rest.greet(sf(sticker), sf(channel), sf(msg), guild.map(sf)).await.map_err(api_err)?;
    Ok(())
}

pub(super) async fn greet_wave(s: Arc<Session>, channel: Id, sticker: Id) -> Result<(), BackendError> {
    s.rest.greet_wave(sf(channel), sf(sticker)).await.map_err(|e| match e {
        phoenix_api::Error::RateLimited { .. } => BackendError::rate_limited(e),
        e => api_err(e),
    })?;
    Ok(())
}

pub(super) fn query_of(req: &SearchRequest) -> SearchQuery {
    SearchQuery {
        content: req.content.clone(),
        author_ids: req.authors.iter().copied().map(sf).collect(),
        mentions: req.mentions.iter().copied().map(sf).collect(),
        channel_ids: req.channels.iter().copied().map(sf).collect(),
        has: req.has.iter().filter_map(|h| HasFilter::parse(h)).collect(),
        min_id: req.min_id.map(sf),
        max_id: req.max_id.map(sf),
        pinned: req.pinned,
        author_types: req.author_types.clone(),
        attachment_extensions: req.attachment_extensions.clone(),
        attachment_filenames: req.attachment_filenames.clone(),
        link_hostnames: req.link_hostnames.clone(),
        sort: match req.sort {
            SortOrder::Newest => SearchSort::Newest,
            SortOrder::Oldest => SearchSort::Oldest,
            SortOrder::Relevance => SearchSort::Relevance,
        },
        offset: req.offset,
        include_nsfw: true,
    }
}

pub(super) async fn search(inner: Arc<Inner>, s: Arc<Session>, req: SearchRequest) -> Result<SearchPage, BackendError> {
    let q = query_of(&req);
    for _ in 0..4 {
        let out = match (req.guild, req.channel) {
            _ if req.all_dms => s.rest.search_dms_tabs(&q, phoenix_backend::rest::search::PAGE).await,
            (Some(g), _) => s.rest.search_guild_messages(sf(g), &q).await,
            (None, Some(c)) => s.rest.search_channel_messages(sf(c), &q).await,
            (None, None) => return Err(BackendError(phoenix_i18n::t!("search.nothing").to_string())),
        }
        .map_err(api_err)?;
        match out {
            SearchOutcome::Results(r) => {
                let hits: Vec<_> = r.hits().cloned().collect();
                let mut users = Vec::new();
                for m in &hits {
                    convert::message_users(m, &mut users);
                }
                inner.emit(AppEvent::Users(users));
                super::ensure_message_authors(&inner, &s, &hits);
                let threads = r.threads.iter().filter_map(search_thread).collect();
                return Ok(SearchPage { total: r.total_results, messages: hits.iter().map(convert::message).collect(), indexing: None, threads });
            }
            SearchOutcome::Indexing { retry_after } if req.report_indexing => return Ok(SearchPage { indexing: Some(retry_after), ..Default::default() }),
            SearchOutcome::Indexing { retry_after } => tokio::time::sleep(Duration::from_secs_f64(retry_after)).await,
        }
    }
    Err(BackendError(phoenix_i18n::t!("search.indexing").to_string()))
}

fn search_thread(c: &phoenix_api::models::Channel) -> Option<phoenix_model::Channel> {
    c.kind.is_thread().then(|| phoenix_model::Channel {
        id: convert::id(c.id),
        guild: c.guild_id.map(convert::id),
        parent: c.parent_id.map(convert::id),
        name: c.display_name().into(),
        topic: None,
        kind: phoenix_model::ChannelKind::Text,
        position: 0,
        unread: false,
        muted: false,
        mentions: 0,
        voice_users: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::{Gif, GifTrending, gif, gif_home, usable};
    use phoenix_api::rest::search::GifCategory;

    #[test]
    fn trending_categories_never_use_a_video_as_their_image() {
        let category = |src: &str| GifCategory { name: "c".into(), src: src.into() };
        let home = gif_home(&GifTrending {
            categories: vec![
                category("https://static.klipy.com/ii/a/cat.mp4"),
                category("https://media.tenor.com/abcdefAAAPo/cat.mp4"),
                category("https://static.klipy.com/ii/a/cat.gif"),
            ],
            gifs: Vec::new(),
        });
        let images: Vec<&str> = home.categories.iter().map(|c| c.preview.as_ref()).collect();
        assert_eq!(images, ["", "https://media.tenor.com/abcdefAAAAM/cat.gif", "https://static.klipy.com/ii/a/cat.gif"]);
    }

    #[test]
    fn a_video_gif_without_a_gif_rendition_shows_its_still_preview() {
        let mut g = Gif {
            src: "https://static.klipy.com/ii/a/cat.mp4".into(),
            preview: "https://static.klipy.com/ii/a/cat.png".into(),
            ..Default::default()
        };
        assert_eq!(gif(&g).preview.as_ref(), "https://static.klipy.com/ii/a/cat.png");
        assert_eq!(gif(&g).media.as_ref(), "https://static.klipy.com/ii/a/cat.mp4");
        g.preview.clear();
        assert_eq!(gif(&g).preview.as_ref(), "");
        g.src = "https://static.klipy.com/ii/a/cat.webp".into();
        assert_eq!(gif(&g).preview.as_ref(), "https://static.klipy.com/ii/a/cat.webp");
    }

    #[test]
    fn role_locked_emojis_need_one_of_their_roles_like_the_emoji_store() {
        assert!(usable::<u64>(&[], None));
        assert!(!usable(&[7u64], None));
        assert!(!usable(&[7u64], Some(&[1, 2])));
        assert!(usable(&[7u64, 9], Some(&[9])));
    }
}
