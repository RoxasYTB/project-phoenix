//! GIF and animated WebP playback. Only the decoder thread owns image::Frames
//! (which is not Send). Layout needs just the canvas and frame delays.
use crate::{Image, ImageId};
use anyhow::{Context as _, Result, ensure};
use image::{
    AnimationDecoder, Delay, Frame, ImageDecoder, ImageFormat,
    codecs::{gif::GifDecoder, webp::WebPDecoder},
};
use parking_lot::Mutex;
use std::{
    collections::VecDeque,
    io::Cursor,
    sync::{Arc, OnceLock, Weak, mpsc},
    time::{Duration, Instant},
};

const BUDGET: usize = 32 * 1024 * 1024;
const IDLE: Duration = Duration::from_secs(2);

#[derive(Clone)]
pub(crate) enum Source {
    // Kept for re-decoding after atlas eviction. Don't retain download buffer slack.
    File(Arc<Box<[u8]>>),
    Embedded(Arc<Image>),
}

impl Source {
    pub(crate) fn file(bytes: Vec<u8>) -> Self {
        use std::hash::{DefaultHasher, Hasher};

        // Different attachment URLs can serve identical media. Share the encoded
        // data, not playback state. A weak reference keeps only the box header
        // after eviction, and a collision can cost a hit but never change pixels.
        if bytes.len() < 64 * 1024 {
            return Self::File(Arc::new(bytes.into_boxed_slice()));
        }
        static SLOTS: [Mutex<Weak<Box<[u8]>>>; 256] =
            [const { Mutex::new(Weak::new()) }; 256];
        let mut hash = DefaultHasher::new();
        hash.write(&bytes);
        let mut slot = SLOTS[hash.finish() as usize % SLOTS.len()].lock();
        if let Some(shared) = slot.upgrade()
            && &**shared == bytes.as_slice()
        {
            return Self::File(shared);
        }
        let shared = Arc::new(bytes.into_boxed_slice());
        *slot = Arc::downgrade(&shared);
        Self::File(shared)
    }
}

impl AsRef<[u8]> for Source {
    fn as_ref(&self) -> &[u8] {
        match self {
            Self::File(bytes) => bytes,
            Self::Embedded(image) => &image.bytes,
        }
    }
}

pub(crate) struct Animation {
    source: Source,
    format: ImageFormat,
    pub size: (u32, u32),
    pub delays: Vec<Delay>,
    frame_bytes: usize,
    playback: Mutex<Playback>,
    // Only callers of the explicit borrowed-pixel API can pin a frame.
    pinned: OnceLock<Vec<OnceLock<Option<Frame>>>>,
}

#[derive(Default)]
struct Playback {
    current: Option<usize>,
    ready: Weak<Frame>,
    pending: bool,
    generation: u64,
    failed: bool,
    deadline: Option<scheduler::Instant>,
}

impl Animation {
    pub fn parse(source: Source, format: ImageFormat) -> Result<Option<Arc<Self>>> {
        let bytes = source.as_ref();
        let mut delays = Vec::new();
        let size = match format {
            ImageFormat::Gif => {
                let mut options = gif::DecodeOptions::new();
                options.skip_frame_decoding(true);
                let mut gif = options.read_info(bytes)?;
                let size = (u32::from(gif.width()), u32::from(gif.height()));
                while let Some(frame) = gif.next_frame_info()? {
                    delays.push(Delay::from_numer_denom_ms(u32::from(frame.delay) * 10, 1));
                }
                size
            }
            ImageFormat::WebP => {
                let webp = WebPDecoder::new(Cursor::new(bytes))?;
                if !webp.has_animation() {
                    return Ok(None);
                }
                let mut chunks = bytes.get(12..).context("missing WebP header")?;
                while let Some(header) = chunks.get(..8) {
                    let n = u32::from_le_bytes(header[4..8].try_into()?) as usize;
                    let body = &chunks[8..];
                    let payload = body.get(..n).context("truncated WebP chunk")?;
                    if &header[..4] == b"ANMF" {
                        let d = payload.get(12..15).context("missing WebP delay")?;
                        delays.push(Delay::from_numer_denom_ms(
                            u32::from_le_bytes([d[0], d[1], d[2], 0]),
                            1,
                        ));
                    }
                    chunks = body
                        .get(n..)
                        .and_then(|rest| rest.get(n % 2..))
                        .unwrap_or_default();
                }
                webp.dimensions()
            }
            _ => return Ok(None),
        };
        ensure!(!delays.is_empty(), "animation contains no frames");
        if delays.len() == 1 {
            return Ok(None);
        }
        let frame_bytes = (size.0 as usize)
            .checked_mul(size.1 as usize)
            .and_then(|n| n.checked_mul(4))
            .context("animation canvas overflow")?;
        ensure!(frame_bytes > 0, "animation has an empty canvas");
        Ok(Some(Arc::new(Self {
            source,
            format,
            size,
            delays,
            frame_bytes,
            playback: Mutex::default(),
            pinned: OnceLock::new(),
        })))
    }

    fn decoder(&self) -> Result<image::Frames<'static>> {
        let reader = Cursor::new(self.source.clone());
        if self.format == ImageFormat::Gif {
            Ok(GifDecoder::new(reader)?.into_frames())
        } else {
            let mut decoder = WebPDecoder::new(reader)?;
            decoder.set_background_color(image::Rgba([0; 4]))?;
            Ok(decoder.into_frames())
        }
    }

    pub fn encoded_len(&self) -> usize {
        self.source.as_ref().len()
    }

    pub fn resident(&self) -> u64 {
        let pins = self.pinned.get().map_or(0, |p| {
            p.iter()
                .filter(|f| matches!(f.get(), Some(Some(_))))
                .count()
        });
        let playing = self.playback.lock().ready.strong_count() != 0;
        (pins + 2 * usize::from(playing)) as u64 * self.frame_bytes as u64
    }

    fn decode_at(&self, index: usize) -> Option<Frame> {
        let mut frames = self.decoder().ok()?;
        frames.nth(index)?.ok().map(bgra)
    }

    pub fn bytes(&self, index: usize) -> Option<&[u8]> {
        let slots = self
            .pinned
            .get_or_init(|| (0..self.delays.len()).map(|_| OnceLock::new()).collect());
        Some(
            slots
                .get(index)?
                .get_or_init(|| self.decode_at(index))
                .as_ref()?
                .buffer()
                .as_raw(),
        )
    }

    pub fn frame(&self, index: usize) -> Option<Arc<Frame>> {
        let state = self.playback.lock();
        if state.current == Some(index)
            && let Some(frame) = state.ready.upgrade()
        {
            return Some(frame);
        }
        drop(state);
        // Direct paint, clipboard or an atlas rebuilt after device loss.
        self.decode_at(index).map(Arc::new)
    }

    fn delay(&self, index: usize) -> Duration {
        Duration::from(self.delays[index]).max(Duration::from_millis(10))
    }

    /// Only visible paints drive the clock. While the next frame is decoding
    /// the previous atlas tile remains on screen, without blocking the UI.
    pub fn present(
        self: &Arc<Self>,
        id: ImageId,
        play: bool,
        now: scheduler::Instant,
    ) -> (Option<(usize, Arc<Frame>)>, Option<scheduler::Instant>) {
        let mut state = self.playback.lock();
        // Take the pixels and their index under the same lock. A worker can
        // replace the pool entry as soon as we release it, before atlas upload.
        let selected = state.current.zip(state.ready.upgrade());
        if selected.is_none() {
            state.current = None;
            state.deadline = None;
        }
        if state.failed {
            return (selected, None);
        }
        if !play {
            state.deadline = None;
        }
        if let Some(index) = state.current {
            if !play {
                return (selected, None);
            }
            let deadline = *state
                .deadline
                .get_or_insert_with(|| now + self.delay(index));
            if now < deadline {
                return (selected, Some(deadline));
            }
        }
        if !state.pending {
            // After eviction restart at the first frame instead of replaying
            // the entire prefix of a long animation just to resume it.
            let index = state.current.map_or(0, |i| (i + 1) % self.delays.len());
            // Base each deadline on the last one, not the eventual paint:
            // decoding and waiting for v-sync must not lengthen every frame.
            let delay = self.delay(index);
            let deadline = state.deadline.map(|due| {
                let next = due + delay;
                if next <= now { now + delay } else { next }
            });
            let job = Job {
                id,
                image: Arc::downgrade(self),
                index,
                generation: state.generation,
                deadline,
            };
            state.pending = SENDER.try_send(job).is_ok();
        }
        (selected, Some(now + Duration::from_millis(8)))
    }

    pub fn discard(&self) {
        let mut state = self.playback.lock();
        state.deadline = None;
        state.current = None;
        state.ready = Weak::new();
        state.pending = false;
        state.generation = state.generation.wrapping_add(1);
    }
}

fn bgra(mut frame: Frame) -> Frame {
    for p in frame.buffer_mut().chunks_exact_mut(4) {
        p.swap(0, 2);
    }
    frame
}

struct Job {
    id: ImageId,
    deadline: Option<scheduler::Instant>,
    generation: u64,
    image: Weak<Animation>,
    index: usize,
}

struct Player {
    id: ImageId,
    image: Weak<Animation>,
    decoder: image::Frames<'static>,
    next: usize,
    frame: Arc<Frame>,
    used: Instant,
    bytes: usize,
}

#[derive(Default)]
struct Pool {
    players: VecDeque<Player>,
    bytes: usize,
}

impl Pool {
    fn expire(&mut self, now: Instant) {
        self.players.retain(|p| {
            let keep = now.saturating_duration_since(p.used) < IDLE
                && p.image.upgrade().is_some_and(|image| {
                    image
                        .playback
                        .lock()
                        .ready
                        .ptr_eq(&Arc::downgrade(&p.frame))
                });
            if !keep {
                self.bytes -= p.bytes;
            }
            keep
        });
    }

    fn decode(&mut self, id: ImageId, image: &Arc<Animation>, index: usize) -> Result<Arc<Frame>> {
        let prior = self
            .players
            .iter()
            .position(|p| p.id == id)
            .and_then(|i| self.players.remove(i));
        if let Some(p) = &prior {
            self.bytes -= p.bytes;
        }
        // The decoder holds its disposal/compositing canvas, plus one BGRA
        // output frame. A single larger canvas can play, but never alongside
        // another resident player. No allocation depends on frame count.
        let bytes = image.frame_bytes.saturating_mul(2);
        while self.bytes.saturating_add(bytes) > BUDGET {
            let Some(old) = self.players.pop_front() else {
                break;
            };
            self.bytes -= old.bytes;
        }
        let (mut decoder, start) = match prior {
            Some(p) if p.next <= index => (p.decoder, p.next),
            _ => (image.decoder()?, 0),
        };
        let frame = Arc::new(bgra(
            decoder
                .nth(index - start)
                .context("missing animation frame")??,
        ));
        self.players.push_back(Player {
            id,
            image: Arc::downgrade(image),
            decoder,
            next: index + 1,
            frame: frame.clone(),
            used: Instant::now(),
            bytes,
        });
        self.bytes += bytes;
        Ok(frame)
    }
}

static SENDER: std::sync::LazyLock<mpsc::SyncSender<Job>> = std::sync::LazyLock::new(|| {
    let (tx, rx) = mpsc::sync_channel::<Job>(128);
    std::thread::Builder::new()
        .name("gpui-animation".into())
        .spawn(move || {
            let mut pool = Pool::default();
            loop {
                let job = if pool.players.is_empty() {
                    let Ok(job) = rx.recv() else { break };
                    job
                } else {
                    match rx.recv_timeout(Duration::from_millis(500)) {
                        Ok(job) => job,
                        Err(mpsc::RecvTimeoutError::Timeout) => {
                            pool.expire(Instant::now());
                            if pool.players.is_empty() && let Some(collect) = crate::RECLAIM_PAGES.get() {
                                collect();
                            }
                            continue;
                        }
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    }
                };
                pool.expire(Instant::now());
                let Some(image) = job.image.upgrade() else {
                    continue;
                };
                // Pool::decode replaces the old player before publishing the
                // next one. Keep the last visible frame paintable in between.
                let _previous = {
                    let state = image.playback.lock();
                    if state.generation != job.generation {
                        continue;
                    }
                    state.ready.upgrade()
                };
                let frame = pool.decode(job.id, &image, job.index);
                let mut state = image.playback.lock();
                if state.generation != job.generation {
                    continue;
                }
                state.pending = false;
                match frame {
                    Ok(frame) => {
                        state.current = Some(job.index);
                        state.ready = Arc::downgrade(&frame);
                        if state.deadline.is_some() {
                            state.deadline = job.deadline;
                        }
                    }
                    Err(e) => {
                        state.failed = true;
                        log::warn!("animation decode failed: {e}");
                    }
                }
            }
        })
        .expect("starting animation decoder");
    tx
});

#[cfg(test)]
mod tests {
    use super::*;
    use gif::{DisposalMethod, Encoder};

    #[test]
    fn repeated_files_share_bytes_only_while_in_use() {
        let data = vec![7; 128 * 1024];
        let Source::File(first) = Source::file(data.clone()) else { unreachable!() };
        let Source::File(second) = Source::file(data.clone()) else { unreachable!() };
        assert!(Arc::ptr_eq(&first, &second));
        let mut different = data;
        different[100] = 1;
        assert_eq!(Source::file(different).as_ref()[100], 1);
        let weak = Arc::downgrade(&first);
        drop((first, second));
        assert!(weak.upgrade().is_none());
    }

    fn gif(width: u16, height: u16, count: usize) -> Arc<Animation> {
        let mut bytes = Vec::new();
        {
            let mut encoder = Encoder::new(
                &mut bytes,
                width,
                height,
                &[255, 0, 0, 0, 255, 0, 0, 0, 255],
            )
            .unwrap();
            for i in 0..count {
                let frame = gif::Frame {
                    left: (i % width as usize) as u16,
                    width: 1,
                    height: 1,
                    delay: 3 + (i % 4) as u16,
                    dispose: if i == 1 {
                        DisposalMethod::Previous
                    } else {
                        DisposalMethod::Keep
                    },
                    buffer: vec![(i % 3) as u8].into(),
                    ..Default::default()
                };
                encoder.write_frame(&frame).unwrap();
            }
        }
        Animation::parse(Source::File(Arc::new(bytes.into_boxed_slice())), ImageFormat::Gif)
            .unwrap()
            .unwrap()
    }

    #[test]
    fn composited_frames_preserve_delays_disposal_and_loop() {
        let image = gif(3, 1, 3);
        assert_eq!(
            image
                .delays
                .iter()
                .copied()
                .map(|d| Duration::from(d).as_millis())
                .collect::<Vec<_>>(),
            [30, 40, 50]
        );
        assert_eq!(image.resident(), 0);
        let mut pool = Pool::default();
        let mut pixels = |i| {
            pool.decode(ImageId(1), &image, i)
                .unwrap()
                .buffer()
                .as_raw()
                .clone()
        };
        let first = pixels(0);
        assert_eq!(first, [0, 0, 255, 255, 0, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(pixels(1), [0, 0, 255, 255, 0, 255, 0, 255, 0, 0, 0, 0]);
        assert_eq!(pixels(2), [0, 0, 255, 255, 0, 0, 0, 0, 255, 0, 0, 255]);
        assert_eq!(pixels(0), first);
        assert_eq!(pool.players.len(), 1);
        assert_eq!(pool.bytes, 24);
    }

    #[test]
    fn shared_budget_reclaims_least_recent_decoder_and_expired_buffers() {
        let mut pool = Pool::default();
        let mut images = Vec::new();
        for id in 0..5 {
            let image = gif(1024, 1024, 2);
            let frame = pool.decode(ImageId(id), &image, 0).unwrap();
            image.playback.lock().ready = Arc::downgrade(&frame);
            images.push(image);
            assert!(pool.bytes <= BUDGET);
        }
        assert_eq!(images[0].resident(), 0);
        assert_eq!(images[4].resident(), 8 << 20);
        images[4].discard();
        pool.expire(Instant::now());
        assert_eq!(pool.bytes, 24 << 20);
        pool.expire(Instant::now() + IDLE);
        assert_eq!(pool.bytes, 0);
        assert!(images.iter().all(|i| i.resident() == 0));
    }

    #[test]
    fn paused_animations_do_not_request_more_frames() {
        let image = gif(3, 1, 3);
        let now = scheduler::Instant::now();
        let frame = Arc::new(image.decode_at(1).unwrap());
        image.playback.lock().current = Some(1);
        image.playback.lock().ready = Arc::downgrade(&frame);
        let present = |play, time| {
            let (selected, wake) = image.present(ImageId(1), play, time);
            let (index, pixels) = selected.unwrap();
            assert_eq!(index, 1);
            assert!(Arc::ptr_eq(&pixels, &frame));
            wake
        };
        assert_eq!(present(false, now), None);
        assert_eq!(present(true, now), Some(now + Duration::from_millis(40)));
        assert_eq!(present(false, now + Duration::from_secs(1)), None);
        assert!(!image.playback.lock().pending);
    }

    #[test]
    fn selection_survives_decoder_advance_and_expiry_before_upload() {
        let image = gif(3, 1, 3);
        let mut pool = Pool::default();
        let id = crate::RenderImage::new(Vec::<Frame>::new()).id;
        let frame = pool.decode(id, &image, 1).unwrap();
        image.playback.lock().current = Some(1);
        image.playback.lock().ready = Arc::downgrade(&frame);
        drop(frame);
        let now = scheduler::Instant::now();
        let (selected, _) = image.present(id, true, now);
        let (index, pixels) = selected.unwrap();
        let next = pool.decode(id, &image, 2).unwrap();
        image.playback.lock().current = Some(2);
        image.playback.lock().ready = Arc::downgrade(&next);
        drop(next);
        pool.expire(Instant::now() + IDLE);
        assert_eq!(index, 1);
        assert_eq!(pixels.buffer().get_pixel(1, 0).0, [0, 255, 0, 255]);
        // The old deadline is still in the future. Never return its stale index.
        let (selected, wake) = image.present(id, true, now);
        assert!(selected.is_none());
        assert!(wake.is_some());
    }

    #[test]
    fn long_gif_uses_one_canvas_and_one_output_not_the_whole_sequence() {
        let image = gif(480, 270, 125);
        let mut pool = Pool::default();
        for index in 0..125 {
            let frame = pool.decode(ImageId(123), &image, index).unwrap();
            assert_eq!(frame.delay(), image.delays[index]);
            assert_eq!(pool.bytes, 480 * 270 * 8);
        }
        assert_eq!(pool.players.len(), 1);
    }
}
