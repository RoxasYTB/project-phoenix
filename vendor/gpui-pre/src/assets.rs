use crate::{DevicePixels, Pixels, Result, SharedString, Size, size};
use smallvec::SmallVec;

use image::{Delay, Frame};
use std::{
    borrow::Cow,
    fmt,
    hash::Hash,
    sync::{
        Arc, OnceLock,
        atomic::{AtomicUsize, Ordering::SeqCst},
    },
};

use parking_lot::Mutex;

/// A source of assets for this app to use.
pub trait AssetSource: 'static + Send + Sync {
    /// Load the given asset from the source path.
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>>;

    /// List the assets at the given path.
    fn list(&self, path: &str) -> Result<Vec<SharedString>>;
}

impl AssetSource for () {
    fn load(&self, _path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        Ok(None)
    }

    fn list(&self, _path: &str) -> Result<Vec<SharedString>> {
        Ok(vec![])
    }
}

/// A unique identifier for the image cache
#[derive(Copy, Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct ImageId(pub usize);

#[derive(PartialEq, Eq, Hash, Clone)]
#[expect(missing_docs)]
pub struct RenderImageParams {
    pub image_id: ImageId,
    pub frame_index: usize,
}

/// A cached and processed image, in BGRA format
pub struct RenderImage {
    /// The ID associated with this image
    pub id: ImageId,
    /// The scale factor of this image on render.
    pub(crate) scale_factor: f32,
    pub(crate) stream: Option<u64>,
    // PHOENIX PATCH: the decoded pixels are freed once every frame sits in a
    // sprite atlas when the image can be decoded again from its encoded bytes.
    // Size, delay and frame count stay here, so layout and animation never need
    // the pixels. A tile missing later (device loss, another window, a dropped
    // tile) decodes them again synchronously inside the same paint, so nothing
    // flashes. `as_bytes` pins the pixels for good, since it hands out a borrow.
    frames: SmallVec<[FrameInfo; 1]>,
    byte_len: u64,
    pub(crate) encoded_len: usize,
    pub(crate) animation: Option<Arc<crate::animation_frames::Animation>>,
    resident: Mutex<Resident>,
    pinned: OnceLock<Arc<SmallVec<[Frame; 1]>>>,
    redecode: Option<Redecode>,
}

type Redecode = Box<dyn Fn() -> Option<SmallVec<[Frame; 1]>> + Send + Sync>;

#[derive(Clone, Copy)]
struct FrameInfo {
    size: Size<DevicePixels>,
    delay: Delay,
}

#[derive(Default)]
struct Resident {
    pixels: Option<Arc<SmallVec<[Frame; 1]>>>,
    uploaded: SmallVec<[u64; 1]>,
    uploaded_count: usize,
}

fn keep_pixels() -> bool {
    static KEEP: OnceLock<bool> = OnceLock::new();
    *KEEP.get_or_init(|| std::env::var_os("PHX_KEEP_IMAGE_PIXELS").is_some())
}

impl PartialEq for RenderImage {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Eq for RenderImage {}

impl RenderImage {
    /// Create a new image from the given data.
    pub fn new(data: impl Into<SmallVec<[Frame; 1]>>) -> Self {
        static NEXT_ID: AtomicUsize = AtomicUsize::new(0);

        let data: SmallVec<[Frame; 1]> = data.into();
        let frames = data
            .iter()
            .map(|frame| {
                let (width, height) = frame.buffer().dimensions();
                FrameInfo {
                    size: size(width.into(), height.into()),
                    delay: frame.delay(),
                }
            })
            .collect();
        let byte_len = data
            .iter()
            .map(|frame| frame.buffer().as_raw().len() as u64)
            .sum();
        Self {
            id: ImageId(NEXT_ID.fetch_add(1, SeqCst)),
            scale_factor: 1.0,
            stream: None,
            frames,
            byte_len,
            encoded_len: 0,
            animation: None,
            resident: Mutex::new(Resident {
                pixels: Some(Arc::new(data)),
                ..Resident::default()
            }),
            pinned: OnceLock::new(),
            redecode: None,
        }
    }

    pub(crate) fn from_raster(source: crate::animation_frames::Source, format: image::ImageFormat) -> Result<Arc<Self>> {
        if matches!(format, image::ImageFormat::Gif | image::ImageFormat::WebP)
            && let Some(animation) = crate::animation_frames::Animation::parse(source.clone(), format)?
        {
            let (w, h) = animation.size;
            let mut image = Self::new(SmallVec::<[Frame; 1]>::new());
            image.frames = animation.delays.iter().map(|&delay| FrameInfo {
                size: size(w.into(), h.into()), delay,
            }).collect();
            image.byte_len = u64::from(w) * u64::from(h) * 4 * 2;
            image.encoded_len = animation.encoded_len();
            image.animation = Some(animation);
            image.stream = Some(!(image.id.0 as u64));
            return Ok(Arc::new(image));
        }
        let frames = crate::decode_static_image(source.as_ref(), format)?;
        let mut image = Self::new(frames);
        image.encoded_len = source.as_ref().len();
        Ok(Arc::new(image.with_redecode(move || {
            crate::decode_static_image(source.as_ref(), format).ok()
        })))
    }

    /// Lets the decoded pixels go once every frame is in the sprite atlas.
    /// `redecode` must give back the exact same frames; it runs when a tile has
    /// to be uploaded again.
    pub fn with_redecode(
        mut self,
        redecode: impl Fn() -> Option<SmallVec<[Frame; 1]>> + Send + Sync + 'static,
    ) -> Self {
        self.redecode = Some(Box::new(redecode));
        self
    }

    /// Decoded footprint charged to caches, including the working set of streamed images.
    pub fn byte_len(&self) -> u64 {
        self.byte_len
    }

    /// Marks this image as one frame of a video stream, so the atlas can reuse the previous frame's tile.
    pub fn with_stream(mut self, stream: u64) -> Self {
        self.stream = Some(stream);
        self
    }

    /// Convert this image into a byte slice.
    pub fn as_bytes(&self, frame_index: usize) -> Option<&[u8]> {
        if frame_index >= self.frames.len() {
            return None;
        }
        if let Some(animation) = &self.animation {
            return animation.bytes(frame_index);
        }
        self.pinned
            .get_or_init(|| self.pixels(true))
            .get(frame_index)
            .map(|frame| frame.buffer().as_raw().as_slice())
    }

    pub(crate) fn upload_pixels(&self) -> Arc<SmallVec<[Frame; 1]>> {
        self.pixels(true)
    }

    pub(crate) fn transient_pixels(&self) -> Arc<SmallVec<[Frame; 1]>> {
        self.pixels(false)
    }

    fn pixels(&self, keep: bool) -> Arc<SmallVec<[Frame; 1]>> {
        if let Some(pixels) = self.pinned.get() {
            return pixels.clone();
        }
        let mut resident = self.resident.lock();
        if let Some(pixels) = &resident.pixels {
            return pixels.clone();
        }
        let pixels = Arc::new(self.decode());
        if keep {
            resident.pixels = Some(pixels.clone());
        }
        pixels
    }

    fn decode(&self) -> SmallVec<[Frame; 1]> {
        let decoded = self.redecode.as_ref().and_then(|redecode| redecode());
        match decoded {
            Some(frames)
                if frames.len() == self.frames.len()
                    && frames.iter().zip(&self.frames).all(|(frame, info)| {
                        let (width, height) = frame.buffer().dimensions();
                        size(DevicePixels::from(width), height.into()) == info.size
                    }) =>
            {
                frames
            }
            _ => self
                .frames
                .iter()
                .map(|info| {
                    Frame::from_parts(
                        image::RgbaImage::new(
                            info.size.width.0.max(0) as u32,
                            info.size.height.0.max(0) as u32,
                        ),
                        0,
                        0,
                        info.delay,
                    )
                })
                .collect(),
        }
    }

    pub(crate) fn note_uploaded(&self, frame_index: usize) {
        if self.redecode.is_none() || frame_index >= self.frames.len() || keep_pixels() {
            return;
        }
        let mut resident = self.resident.lock();
        if resident.pixels.is_none() || self.pinned.get().is_some() {
            return;
        }
        let (word, bit) = (frame_index / 64, 1u64 << (frame_index % 64));
        if resident.uploaded.len() <= word {
            resident.uploaded.resize(word + 1, 0);
        }
        if resident.uploaded[word] & bit == 0 {
            resident.uploaded[word] |= bit;
            resident.uploaded_count += 1;
        }
        if resident.uploaded_count < self.frames.len() {
            return;
        }
        let freed = std::mem::take(&mut *resident);
        drop(resident);
        drop(freed);
    }

    /// Pixel bytes currently held on the CPU, without triggering a decode.
    pub fn resident_byte_len(&self) -> u64 {
        if let Some(animation) = &self.animation {
            return animation.resident();
        }
        if self.pinned.get().is_some() || self.resident.lock().pixels.is_some() {
            self.byte_len
        } else {
            0
        }
    }

    /// Size of the original raster file held by the image asset loader.
    pub fn encoded_byte_len(&self) -> u64 {
        self.encoded_len as u64
    }

    /// Release an idle image's pixels even if only part of an animation
    /// reached the atlas. Missing tiles can be rebuilt from the original file.
    pub fn discard_decoded_pixels(&self) -> u64 {
        if let Some(animation) = &self.animation {
            let before = animation.resident();
            animation.discard();
            return before.saturating_sub(animation.resident());
        }
        if self.redecode.is_none() || keep_pixels() || self.pinned.get().is_some() {
            return 0;
        }
        let old = std::mem::take(&mut *self.resident.lock());
        if old.pixels.is_some() { self.byte_len } else { 0 }
    }

    /// Get the size of this image, in pixels.
    pub fn size(&self, frame_index: usize) -> Size<DevicePixels> {
        self.frames
            .get(frame_index)
            .map(|frame| frame.size)
            .unwrap_or_default()
    }

    /// Get the size of this image, in pixels for display, adjusted for the scale factor.
    pub(crate) fn render_size(&self, frame_index: usize) -> Size<Pixels> {
        self.size(frame_index)
            .map(|v| (v.0 as f32 / self.scale_factor).into())
    }

    /// Get the delay of this frame from the previous
    pub fn delay(&self, frame_index: usize) -> Delay {
        self.frames
            .get(frame_index)
            .map(|frame| frame.delay)
            .unwrap_or(Delay::from_numer_denom_ms(100, 1))
    }

    /// Get the number of frames for this image.
    pub fn frame_count(&self) -> usize {
        self.frames.len()
    }
}

impl fmt::Debug for RenderImage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ImageData")
            .field("id", &self.id)
            .field(
                "size",
                &self
                    .frames
                    .first()
                    .map(|frame| (frame.size.width.0 as u32, frame.size.height.0 as u32)),
            )
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smallvec::SmallVec;

    #[test]
    fn empty_render_image_does_not_panic() {
        let image = RenderImage::new(SmallVec::new());
        assert_eq!(image.frame_count(), 0);
        assert_eq!(image.size(0), Size::default());
        assert_eq!(image.as_bytes(0), None);
        assert_eq!(image.render_size(0), Size::default());
        assert_eq!(image.delay(0), Delay::from_numer_denom_ms(100, 1));
        let _ = format!("{image:?}");
    }

    fn frames(count: u8) -> SmallVec<[Frame; 1]> {
        (0..count)
            .map(|i| {
                Frame::from_parts(
                    image::RgbaImage::from_pixel(3, 2, image::Rgba([i, 10, 20, 255])),
                    0,
                    0,
                    Delay::from_numer_denom_ms(40 + i as u32, 1),
                )
            })
            .collect()
    }

    fn raw(frames: &[Frame]) -> Vec<Vec<u8>> {
        frames.iter().map(|f| f.buffer().as_raw().clone()).collect()
    }

    fn redecodable(count: u8) -> (RenderImage, std::sync::Arc<AtomicUsize>) {
        let decodes = std::sync::Arc::new(AtomicUsize::new(0));
        let counter = decodes.clone();
        let image = RenderImage::new(frames(count)).with_redecode(move || {
            counter.fetch_add(1, SeqCst);
            Some(frames(count))
        });
        (image, decodes)
    }

    #[test]
    fn pixels_are_freed_once_every_frame_is_uploaded_and_come_back_identical() {
        let (image, decodes) = redecodable(3);
        assert_eq!(image.resident_byte_len(), 72);
        image.note_uploaded(0);
        image.note_uploaded(1);
        image.note_uploaded(1);
        assert_eq!(image.resident_byte_len(), 72);
        image.note_uploaded(2);
        assert_eq!(image.resident_byte_len(), 0);
        assert_eq!(image.byte_len(), 72);
        assert_eq!(image.frame_count(), 3);
        assert_eq!(image.size(2), size(3.into(), 2.into()));
        assert_eq!(image.delay(1), Delay::from_numer_denom_ms(41, 1));
        assert_eq!(decodes.load(SeqCst), 0);

        assert_eq!(raw(&image.transient_pixels()), raw(&frames(3)));
        assert_eq!(image.resident_byte_len(), 0);
        assert_eq!(raw(&image.upload_pixels()), raw(&frames(3)));
        assert_eq!(image.resident_byte_len(), 72);
        assert_eq!(decodes.load(SeqCst), 2);
        for i in 0..3 {
            image.note_uploaded(i);
        }
        assert_eq!(image.resident_byte_len(), 0);
    }

    #[test]
    fn idle_partial_animation_drops_without_decoding_and_restores_on_demand() {
        let (image, decodes) = redecodable(3);
        image.note_uploaded(0);
        assert_eq!(image.discard_decoded_pixels(), 72);
        assert_eq!(image.discard_decoded_pixels(), 0);
        assert_eq!(image.resident_byte_len(), 0);
        assert_eq!(decodes.load(SeqCst), 0);
        assert_eq!(raw(&image.upload_pixels()), raw(&frames(3)));
        assert_eq!(decodes.load(SeqCst), 1);
        image.note_uploaded(1);
        image.note_uploaded(2);
        assert_eq!(image.resident_byte_len(), 72);
        image.note_uploaded(0);
        assert_eq!(image.resident_byte_len(), 0);
    }

    #[test]
    fn as_bytes_pins_the_pixels() {
        let (image, _) = redecodable(1);
        image.note_uploaded(0);
        assert_eq!(image.resident_byte_len(), 0);
        let bytes = image.as_bytes(0).unwrap().to_vec();
        assert_eq!(bytes, raw(&frames(1))[0]);
        image.note_uploaded(0);
        assert_eq!(image.resident_byte_len(), 24);
        assert_eq!(image.discard_decoded_pixels(), 0);
        assert_eq!(image.as_bytes(0).unwrap(), &bytes[..]);
        assert_eq!(image.as_bytes(1), None);
    }

    #[test]
    fn images_without_a_source_keep_their_pixels() {
        let image = RenderImage::new(frames(2));
        image.note_uploaded(0);
        image.note_uploaded(1);
        assert_eq!(image.discard_decoded_pixels(), 0);
        assert_eq!(image.resident_byte_len(), 48);
        assert_eq!(raw(&image.upload_pixels()), raw(&frames(2)));
    }

    #[test]
    fn a_source_that_no_longer_decodes_gives_blank_frames_of_the_same_size() {
        let image = RenderImage::new(frames(1)).with_redecode(|| None);
        image.note_uploaded(0);
        let pixels = image.upload_pixels();
        assert_eq!(pixels[0].buffer().dimensions(), (3, 2));
        assert!(pixels[0].buffer().as_raw().iter().all(|b| *b == 0));
    }
}
