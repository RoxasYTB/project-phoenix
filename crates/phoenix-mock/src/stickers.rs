use phoenix_backend::types::pickers::{GifItem, StickerData, StickerPackData};
use phoenix_model::{Attachment, AttachmentKind, Id, Message, StickerFormat};

const GUILD_STICKER_BASE: u64 = 800_000;
const SPARK: Id = Id(801_001);
const GIF_HOST: &str = "media.tenor.com";
const GIF_PREFIX: &str = "/phx-demo/";
const PICKER_GIFS: u32 = 24;
const MESSAGE_GIFS: u32 = 6;
pub(crate) const GIF_CHANNEL: Id = Id(1002);

pub(crate) fn for_guild(guild: Id) -> Option<StickerData> {
    (100..110).contains(&guild.0).then(|| StickerData {
        id: Id(GUILD_STICKER_BASE + guild.0),
        name: "Phoenix".into(),
        description: "The Phoenix mascot".into(),
        tags: "phoenix, bird".into(),
        format: StickerFormat::Png,
        guild: Some(guild),
    })
}

fn spark() -> StickerData {
    StickerData {
        id: SPARK,
        name: "Spark".into(),
        description: "A twinkling golden star".into(),
        tags: "star, spark, celebrate".into(),
        format: StickerFormat::Lottie,
        guild: None,
    }
}

pub(crate) fn pack() -> StickerPackData {
    StickerPackData {
        id: Id(801_000),
        name: "Demo greetings".into(),
        stickers: vec![spark()],
    }
}

pub(crate) fn by_id(id: Id) -> Option<StickerData> {
    if id == SPARK {
        return Some(spark());
    }
    for_guild(Id(id.0.checked_sub(GUILD_STICKER_BASE)?))
}

pub(crate) fn gifs_enabled() -> bool {
    std::env::var("PHX_DEMO_GIF").is_ok_and(|v| v == "1")
}

fn gif_shape(n: u32) -> Option<(u32, u32, u32)> {
    if n < PICKER_GIFS {
        Some((220, [124, 165, 220][(n % 3) as usize], [20, 32, 48][(n / 3 % 3) as usize]))
    } else {
        (n < PICKER_GIFS + MESSAGE_GIFS).then_some((480, 270, 40))
    }
}

fn gif_url(n: u32) -> String {
    format!("https://{GIF_HOST}{GIF_PREFIX}{n}.gif")
}

pub(crate) fn picker_gifs() -> Vec<GifItem> {
    (0..PICKER_GIFS)
        .filter_map(|n| {
            let (width, height, _) = gif_shape(n)?;
            let url: gpui::SharedString = gif_url(n).into();
            Some(GifItem { url: url.clone(), preview: url.clone(), media: url, width, height })
        })
        .collect()
}

pub(crate) fn gif_messages(channel: Id, author: Id, next_id: &mut u64, after: i64) -> Vec<Message> {
    (PICKER_GIFS..PICKER_GIFS + MESSAGE_GIFS)
        .zip(1i64..)
        .filter_map(|(n, k)| {
            let (width, height, _) = gif_shape(n)?;
            *next_id += 1;
            let attachment = Attachment {
                id: Id(802_000 + u64::from(n)),
                filename: format!("demo-{n}.gif").into(),
                url: gif_url(n).into(),
                width,
                height,
                is_image: true,
                kind: AttachmentKind::Image,
                ..Default::default()
            };
            Some(Message { id: Id(*next_id), channel, author, timestamp: after + k * 60, attachments: vec![attachment], ..Default::default() })
        })
        .collect()
}

fn encode_gif(seed: u32, width: u32, height: u32, frames: u32) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut encoder = image::codecs::gif::GifEncoder::new_with_speed(&mut out, 30);
    encoder.set_repeat(image::codecs::gif::Repeat::Infinite).ok()?;
    for f in 0..frames {
        let shift = f * width / frames;
        let buffer = image::RgbaImage::from_fn(width, height, |x, y| {
            let band = ((x + shift) / 16 + y / 16 + seed) % 6;
            let shade = (y * 160 / height) as u8;
            let base = 40 + band as u8 * 30;
            image::Rgba([base, shade.wrapping_add((seed as u8).wrapping_mul(37)), 230 - base, 255])
        });
        encoder.encode_frame(image::Frame::from_parts(buffer, 0, 0, image::Delay::from_numer_denom_ms(60, 1))).ok()?;
    }
    drop(encoder);
    Some(out)
}

pub(crate) fn gif_media(host: &str, path: &str) -> Option<Vec<u8>> {
    if host != GIF_HOST {
        return None;
    }
    let n: u32 = path.strip_prefix(GIF_PREFIX)?.strip_suffix(".gif")?.parse().ok()?;
    let (width, height, frames) = gif_shape(n)?;
    encode_gif(n, width, height, frames)
}

pub(crate) fn media(host: &str, path: &str) -> Option<(&'static str, &'static [u8])> {
    let (id, ext) = path.strip_prefix("/stickers/")?.split_once('.')?;
    let sticker = by_id(Id(id.parse().ok()?))?;
    match (host, ext, sticker.format) {
        ("media.discordapp.net", "png", StickerFormat::Png) => Some((
            "image/png",
            include_bytes!("../../../packaging/icons/hicolor/128x128/apps/io.github.RoxasYTB.DiscordPhoenix.png"),
        )),
        ("cdn.discordapp.com", "json", StickerFormat::Lottie) => Some(("application/json", include_bytes!("spark.json"))),
        _ => None,
    }
}

#[cfg(test)]
mod gif_tests {
    use super::*;
    use image::AnimationDecoder;

    #[test]
    fn synthetic_gifs_are_animated_at_the_announced_size() {
        let items = picker_gifs();
        assert_eq!(items.len(), PICKER_GIFS as usize);
        let mut next_id = 0;
        let messages = gif_messages(GIF_CHANNEL, Id(2), &mut next_id, 0);
        assert_eq!(messages.len(), MESSAGE_GIFS as usize);
        for (url, width, height) in [
            (items[0].preview.to_string(), items[0].width, items[0].height),
            (messages[0].attachments[0].url.to_string(), messages[0].attachments[0].width, messages[0].attachments[0].height),
        ] {
            let path = url.strip_prefix("https://media.tenor.com").unwrap();
            let bytes = gif_media(GIF_HOST, path).unwrap();
            let decoder = image::codecs::gif::GifDecoder::new(std::io::Cursor::new(bytes)).unwrap();
            let frames = decoder.into_frames().collect_frames().unwrap();
            assert!(frames.len() > 1);
            assert!(frames.iter().all(|f| f.buffer().dimensions() == (width, height)));
            assert_ne!(frames[0].buffer(), frames[1].buffer());
        }
        assert!(gif_media(GIF_HOST, "/phx-demo/9999.gif").is_none());
        assert!(gif_media("cdn.discordapp.com", "/phx-demo/0.gif").is_none());
    }
}
