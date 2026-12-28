// PHOENIX PATCH: large animations keep their encoded bytes and decode one frame
// ahead on a single thread, which owns the decoders since `image::Frames` is not
// `Send`.
use std::{
    io::Cursor,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{Arc, OnceLock, Weak, mpsc},
    time::Duration,
};

use collections::FxHashMap;
use image::{
    AnimationDecoder, Delay, Frame, Frames, ImageFormat, Rgba,
    codecs::{gif::GifDecoder, webp::WebPDecoder},
};
use parking_lot::Mutex;
use scheduler::Instant;

use crate::ImageId;

const LATE_RETRY: Duration = Duration::from_millis(10);

#[derive(Clone)]
pub(crate) struct Encoded(pub(crate) Arc<dyn AsRef<[u8]> + Send + Sync>);

impl AsRef<[u8]> for Encoded {
    fn as_ref(&self) -> &[u8] {
        (*self.0).as_ref()
    }
}

#[derive(Clone, Copy)]
pub(crate) struct StreamFrame {
    pub(crate) source: usize,
    pub(crate) delay: Delay,
}

struct Job {
    bytes: Encoded,
    format: ImageFormat,
    frames: Vec<StreamFrame>,
}

struct State {
    index: usize,
    shown: Arc<Frame>,
    next: Option<Arc<Frame>>,
    requested: bool,
    broken: bool,
    due: Option<Instant>,
    drawn: Option<(u64, u64)>,
}

pub(crate) struct Player {
    id: ImageId,
    first: Arc<Frame>,
    job: Arc<Job>,
    state: Arc<Mutex<State>>,
}

impl Player {
    pub(crate) fn new(
        id: ImageId,
        first: Frame,
        frames: Vec<StreamFrame>,
        bytes: Encoded,
        format: ImageFormat,
    ) -> Self {
        let first = Arc::new(first);
        Self {
            id,
            job: Arc::new(Job {
                bytes,
                format,
                frames,
            }),
            state: Arc::new(Mutex::new(State {
                index: 0,
                shown: first.clone(),
                next: None,
                requested: false,
                broken: false,
                due: None,
                drawn: None,
            })),
            first,
        }
    }

    pub(crate) fn first(&self) -> Arc<Frame> {
        self.first.clone()
    }

    pub(crate) fn shown(&self) -> (usize, Arc<Frame>) {
        let state = self.state.lock();
        (state.index, state.shown.clone())
    }

    pub(crate) fn resident_bytes(&self) -> u64 {
        let state = self.state.lock();
        let len = |frame: &Arc<Frame>| frame.buffer().as_raw().len() as u64;
        let shown = if Arc::ptr_eq(&state.shown, &self.first) {
            0
        } else {
            len(&state.shown)
        };
        len(&self.first) + shown + state.next.as_ref().map_or(0, len)
    }

    pub(crate) fn tick(&self, now: Instant, draw: (u64, u64)) -> Option<Instant> {
        let mut state = self.state.lock();
        let count = self.job.frames.len();
        let delay = |index: usize| Duration::from(self.job.frames[index].delay);
        if state.drawn != Some(draw) {
            state.drawn = Some(draw);
            match state.due {
                None => state.due = Some(now + delay(state.index)),
                Some(due) if now >= due => {
                    if let Some(next) = state.next.take() {
                        state.index = (state.index + 1) % count;
                        state.shown = next;
                        state.requested = false;
                        let delay = delay(state.index);
                        state.due = Some(if due + delay > now {
                            due + delay
                        } else {
                            now + delay
                        });
                    }
                }
                Some(_) => {}
            }
            if state.next.is_none() && !state.requested && !state.broken {
                state.requested = send(Command::Decode {
                    id: self.id,
                    index: (state.index + 1) % count,
                    job: self.job.clone(),
                    state: Arc::downgrade(&self.state),
                });
            }
        }
        match state.due {
            Some(due) if due > now => Some(due),
            _ if state.broken => None,
            _ => Some(now + LATE_RETRY),
        }
    }

    pub(crate) fn pause(&self, window: u64) {
        let mut state = self.state.lock();
        if state.drawn.is_some_and(|(drawn, _)| drawn == window) {
            state.due = None;
        }
    }

    pub(crate) fn close(&self) {
        let mut state = self.state.lock();
        state.next = None;
        state.requested = false;
        state.due = None;
        state.drawn = None;
        send(Command::Close(self.id));
    }

    #[cfg(test)]
    pub(crate) fn decoder_is_open(&self) -> bool {
        let (reply, answer) = mpsc::channel();
        send(Command::IsOpen(self.id, reply));
        answer.recv().unwrap_or(false)
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        send(Command::Close(self.id));
    }
}

enum Command {
    Decode {
        id: ImageId,
        index: usize,
        job: Arc<Job>,
        state: Weak<Mutex<State>>,
    },
    Close(ImageId),
    #[cfg(test)]
    IsOpen(ImageId, mpsc::Sender<bool>),
}

fn send(command: Command) -> bool {
    static THREAD: OnceLock<Option<mpsc::Sender<Command>>> = OnceLock::new();
    THREAD
        .get_or_init(|| {
            let (sender, receiver) = mpsc::channel();
            std::thread::Builder::new()
                .name("phoenix-anim".into())
                .spawn(move || run(receiver))
                .ok()
                .map(|_| sender)
        })
        .as_ref()
        .is_some_and(|sender| sender.send(command).is_ok())
}

fn run(commands: mpsc::Receiver<Command>) {
    let mut decoders: FxHashMap<ImageId, Decoder> = FxHashMap::default();
    for command in commands {
        match command {
            Command::Decode {
                id,
                index,
                job,
                state,
            } => {
                let Some(state) = state.upgrade() else {
                    decoders.remove(&id);
                    continue;
                };
                let decoder = decoders.entry(id).or_default();
                let frame = catch_unwind(AssertUnwindSafe(|| decoder.frame(&job, index)))
                    .ok()
                    .flatten();
                if frame.is_none() {
                    decoders.remove(&id);
                }
                let mut state = state.lock();
                match frame {
                    Some(frame)
                        if state.requested && (state.index + 1) % job.frames.len() == index =>
                    {
                        state.next = Some(Arc::new(frame));
                    }
                    Some(_) => {}
                    None => state.broken = true,
                }
            }
            Command::Close(id) => {
                decoders.remove(&id);
            }
            #[cfg(test)]
            Command::IsOpen(id, reply) => {
                reply.send(decoders.contains_key(&id)).ok();
            }
        }
    }
}

#[derive(Default)]
struct Decoder {
    frames: Option<Frames<'static>>,
    decoded: usize,
}

impl Decoder {
    fn frame(&mut self, job: &Job, index: usize) -> Option<Frame> {
        let wanted = job.frames.get(index)?;
        if self.frames.is_none() || self.decoded > wanted.source {
            self.frames = None;
            self.frames = Some(open(job.bytes.clone(), job.format)?);
            self.decoded = 0;
        }
        for frame in self.frames.as_mut()? {
            let Ok(mut frame) = frame else {
                continue;
            };
            self.decoded += 1;
            if self.decoded > wanted.source {
                for pixel in frame.buffer_mut().chunks_exact_mut(4) {
                    pixel.swap(0, 2);
                }
                return Some(frame);
            }
        }
        None
    }
}

fn open(bytes: Encoded, format: ImageFormat) -> Option<Frames<'static>> {
    let bytes = Cursor::new(bytes);
    match format {
        ImageFormat::Gif => Some(GifDecoder::new(bytes).ok()?.into_frames()),
        ImageFormat::WebP => {
            let mut decoder = WebPDecoder::new(bytes).ok()?;
            let _ = decoder.set_background_color(Rgba([0, 0, 0, 0]));
            Some(decoder.into_frames())
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::{io::Cursor, sync::Arc, time::Duration};

    use image::{Frame, ImageFormat, Rgba, RgbaImage};

    use crate::{
        Context, Encoded, ImageSource, InteractiveElement as _, IntoElement, ParentElement as _,
        Render, RenderImage, Styled as _, TestAppContext, VisualTestContext, Window,
        decode_raster_image, div, img, px, releasable_image,
    };

    const SIDE: u16 = 256;
    const FRAMES: usize = 8;

    fn gif() -> Vec<u8> {
        let mut out = b"GIF89a".to_vec();
        out.extend(SIDE.to_le_bytes());
        out.extend(SIDE.to_le_bytes());
        out.extend([0xf7, 0, 0]);
        out.extend((0..=255u8).flat_map(|i| [i, i.wrapping_mul(3), 255 - i]));
        for n in 0..FRAMES as u16 {
            let disposal = (n % 3 + 1) as u8;
            let (left, top, width, height) = match n {
                0 => (0, 0, SIDE, SIDE),
                _ => (n * 11, n * 7, 100u16, 90u16),
            };
            out.extend([0x21, 0xf9, 4, disposal << 2 | 1]);
            out.extend((5 + n % 2).to_le_bytes());
            out.extend([0, 0, 0x2c]);
            for value in [left, top, width, height] {
                out.extend(value.to_le_bytes());
            }
            out.extend([0, 8]);
            let mut codes = Vec::new();
            for i in 0..u32::from(width) * u32::from(height) {
                if i % 250 == 0 {
                    codes.push(256u32);
                }
                let (x, y) = (i % u32::from(width), i / u32::from(width));
                codes.push(if (x / 8 + y / 8) % 3 == 0 {
                    0
                } else {
                    (x + y + u32::from(n) * 37) % 255 + 1
                });
            }
            codes.push(257);
            let (mut data, mut bits, mut held) = (Vec::new(), 0u32, 0);
            for code in codes {
                bits |= code << held;
                held += 9;
                while held >= 8 {
                    data.push(bits as u8);
                    bits >>= 8;
                    held -= 8;
                }
            }
            if held > 0 {
                data.push(bits as u8);
            }
            for block in data.chunks(255) {
                out.push(block.len() as u8);
                out.extend_from_slice(block);
            }
            out.push(0);
        }
        out.push(0x3b);
        out
    }

    fn chunk(name: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut out = name.to_vec();
        out.extend((data.len() as u32).to_le_bytes());
        out.extend_from_slice(data);
        if data.len() % 2 == 1 {
            out.push(0);
        }
        out
    }

    fn webp() -> Vec<u8> {
        let u24 = |v: u32| v.to_le_bytes()[..3].to_vec();
        let side = u32::from(SIDE);
        let mut body = b"WEBP".to_vec();
        body.extend(chunk(
            b"VP8X",
            &[vec![0x12, 0, 0, 0], u24(side - 1), u24(side - 1)].concat(),
        ));
        body.extend(chunk(b"ANIM", &[0; 6]));
        for n in 0..FRAMES as u32 {
            let picture = RgbaImage::from_fn(96, 80, |x, y| {
                Rgba([
                    (x + n * 29) as u8,
                    y as u8,
                    90,
                    if (x / 8 + y / 8) % 3 == 0 { 0 } else { 255 },
                ])
            });
            let mut still = Vec::new();
            picture
                .write_to(&mut Cursor::new(&mut still), ImageFormat::WebP)
                .unwrap();
            let frame = [
                u24(n * 9),
                u24(n * 5),
                u24(95),
                u24(79),
                u24(50 + n % 2 * 10),
                vec![(n % 2) as u8],
                still[12..].to_vec(),
            ]
            .concat();
            body.extend(chunk(b"ANMF", &frame));
        }
        let mut out = b"RIFF".to_vec();
        out.extend((body.len() as u32).to_le_bytes());
        out.extend(body);
        out
    }

    fn streamed(bytes: Vec<u8>, format: ImageFormat) -> Arc<RenderImage> {
        Arc::new(releasable_image(Encoded(Arc::new(bytes)), format).unwrap())
    }

    struct Pictures {
        image: Arc<RenderImage>,
        count: usize,
        named: bool,
        left: f32,
    }

    impl Render for Pictures {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let mut row = div().flex().relative().left(px(self.left)).size_full();
            for n in 0..self.count {
                let picture = img(ImageSource::Render(self.image.clone()));
                row = if self.named {
                    row.child(picture.id(("picture", n)).size(px(40.)))
                } else {
                    row.child(picture.size(px(40.)))
                };
            }
            row
        }
    }

    fn open<'a>(
        cx: &'a mut TestAppContext,
        image: &Arc<RenderImage>,
        count: usize,
        named: bool,
        left: f32,
    ) -> (crate::Entity<Pictures>, &'a mut VisualTestContext) {
        let image = image.clone();
        let (view, cx) = cx.add_window_view(|_, _| Pictures {
            image,
            count,
            named,
            left,
        });
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked();
        (view, cx)
    }

    fn draw_after(view: &crate::Entity<Pictures>, image: &RenderImage, cx: &mut VisualTestContext) {
        image.player().unwrap().decoder_is_open();
        std::thread::sleep(Duration::from_millis(80));
        view.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
    }

    fn tiles(image: &RenderImage, cx: &mut VisualTestContext) -> usize {
        cx.update(|window, _| {
            (0..image.frame_count())
                .filter(|&frame_index| window.has_atlas_frame(image, frame_index))
                .count()
        })
    }

    fn plays_like_the_full_decode(
        bytes: Vec<u8>,
        format: ImageFormat,
        count: usize,
        cx: &mut TestAppContext,
    ) {
        let full: Vec<Frame> = decode_raster_image(&bytes, format).unwrap().into_vec();
        let image = streamed(bytes, format);
        assert!(image.is_streamed());
        assert_eq!(image.frame_count(), FRAMES);
        assert_eq!(full.len(), FRAMES);
        for (i, frame) in full.iter().enumerate() {
            assert_eq!(image.delay(i), frame.delay());
        }
        let frame_len = u64::from(SIDE) * u64::from(SIDE) * 4;
        assert!(image.memory_len() <= 4 * frame_len);
        let (view, cx) = open(cx, &image, count, true, 0.);
        let start = image.player().unwrap().shown().0;
        assert_eq!(start, 0);
        for step in 1..=FRAMES * 3 / 2 {
            draw_after(&view, &image, cx);
            let (index, shown) = image.player().unwrap().shown();
            assert_eq!(index, step % FRAMES, "step {step}");
            assert!(
                shown.buffer().as_raw() == full[index].buffer().as_raw(),
                "pixels of frame {index}"
            );
            assert_eq!(tiles(&image, cx), 1);
            assert!(image.resident_bytes() <= 3 * frame_len);
        }
        cx.update(|window, _| window.drop_image(image.clone()))
            .unwrap();
        assert!(!image.player().unwrap().decoder_is_open());
        assert_eq!(tiles(&image, cx), 0);
    }

    #[gpui::test]
    fn a_large_gif_plays_like_its_full_decode(cx: &mut TestAppContext) {
        plays_like_the_full_decode(gif(), ImageFormat::Gif, 1, cx);
    }

    #[gpui::test]
    fn a_large_webp_plays_like_its_full_decode(cx: &mut TestAppContext) {
        plays_like_the_full_decode(webp(), ImageFormat::WebP, 1, cx);
    }

    #[gpui::test]
    fn two_elements_of_one_animation_move_together(cx: &mut TestAppContext) {
        plays_like_the_full_decode(gif(), ImageFormat::Gif, 2, cx);
    }

    #[gpui::test]
    fn an_animation_out_of_sight_or_without_an_id_decodes_nothing(cx: &mut TestAppContext) {
        for (named, left) in [(true, 5000.), (false, 0.)] {
            let image = streamed(gif(), ImageFormat::Gif);
            let (view, window) = open(cx, &image, 1, named, left);
            for _ in 0..3 {
                draw_after(&view, &image, window);
            }
            assert_eq!(image.player().unwrap().shown().0, 0);
            assert!(!image.player().unwrap().decoder_is_open());
        }
    }

    fn flat_gif(width: u16, height: u16, count: u8) -> Arc<RenderImage> {
        let mut bytes = Vec::new();
        image::codecs::gif::GifEncoder::new_with_speed(&mut bytes, 30)
            .encode_frames((0..count).map(|i| {
                let colour = Rgba([i * 5, 0, 0, 255]);
                Frame::new(RgbaImage::from_pixel(width.into(), height.into(), colour))
            }))
            .unwrap();
        streamed(bytes, ImageFormat::Gif)
    }

    #[test]
    fn few_or_very_large_frames_are_not_streamed() {
        for (width, height, count) in [(1024, 1024, 2), (1024, 1024, 4), (1100, 1000, 6)] {
            let image = flat_gif(width, height, count);
            assert!(!image.is_streamed(), "{width}x{height}x{count}");
            assert_eq!(image.frame_count(), usize::from(count));
            let frame = u64::from(width) * u64::from(height) * 4;
            assert_eq!(image.memory_len(), frame * u64::from(count));
            assert_eq!(image.resident_bytes(), image.memory_len());
        }
    }

    #[test]
    fn channel_and_picker_previews_are_streamed() {
        for (width, height, count) in [(480, 270, 40), (220, 124, 20), (220, 220, 48)] {
            assert!(
                flat_gif(width, height, count).is_streamed(),
                "{width}x{height}x{count}"
            );
        }
    }

    #[test]
    fn a_small_animation_keeps_every_frame() {
        let mut bytes = Vec::new();
        image::codecs::gif::GifEncoder::new(&mut bytes)
            .encode_frames(
                (0..3).map(|i| Frame::new(RgbaImage::from_pixel(8, 8, Rgba([i * 80, 0, 0, 255])))),
            )
            .unwrap();
        let image = streamed(bytes, ImageFormat::Gif);
        assert!(!image.is_streamed());
        assert_eq!(
            (image.frame_count(), image.memory_len()),
            (3, 3 * 8 * 8 * 4)
        );
    }
}
