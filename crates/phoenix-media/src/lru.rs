use std::{
    cell::RefCell,
    collections::{HashMap, HashSet, VecDeque},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use gpui::{
    AnyElement, App, AppContext, Bounds, Element, ElementId, Entity, Global, GlobalElementId, ImageCache, ImageCacheError, ImageCacheItem, InspectorElementId, IntoElement, LayoutId,
    ParentElement, Pixels, RenderImage, Resource, SharedString, Styled, WeakEntity, Window, hash,
};

pub const BUDGET_BYTES: u64 = 32 * 1024 * 1024;
pub const RECENT_EXTRA_BYTES: u64 = 32 * 1024 * 1024;
const RECENT_CONTEXTS: usize = 14;
const KEEP_FRAMES: u64 = 2;
pub(super) const KEEP_FOR: Duration = Duration::from_secs(5);
const MAX_FAILED_ITEMS: usize = 512;
const SWEEP_EVERY: u64 = 64;
const RECLAIM_BYTES: u64 = 4 * 1024 * 1024;

static FRAME: AtomicU64 = AtomicU64::new(1);

thread_local! {
    static CONTEXT: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    static RECENT: RefCell<VecDeque<u64>> = const { RefCell::new(VecDeque::new()) };
    static DRAW: std::cell::Cell<u64> = const { std::cell::Cell::new(1) };
    static REGION: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static LAID_OUT: RefCell<[u64; REGIONS]> = const { RefCell::new([0; REGIONS]) };
    static MOUNTED: RefCell<[bool; REGIONS]> = const { RefCell::new([false; REGIONS]) };
    static READY: RefCell<HashSet<u64>> = RefCell::new(HashSet::new());
}

const REGIONS: usize = 16;

fn laid_out(region: usize) -> u64 {
    LAID_OUT.with_borrow(|l| l.get(region).copied().unwrap_or(0))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Seen {
    region: usize,
    layout: u64,
    untracked: u64,
}

impl Seen {
    pub fn mark(&mut self) {
        let region = REGION.get();
        *self = self.load(region, laid_out(region), DRAW.get());
    }

    pub fn left_screen(self) -> bool {
        self.off_screen(laid_out)
    }

    pub(super) fn untracked(self) -> bool {
        self.region == 0
    }

    fn load(self, region: usize, layout: u64, draw: u64) -> Self {
        if region == 0 {
            Seen { region: 0, layout: 0, untracked: draw }
        } else if self.untracked == draw {
            self
        } else {
            Seen { region, layout, untracked: self.untracked }
        }
    }

    fn off_screen(self, laid_out: impl Fn(usize) -> u64) -> bool {
        self.region != 0 && laid_out(self.region) > self.layout
    }
}

pub struct Tracked {
    region: usize,
    child: AnyElement,
}

pub fn tracked(region: usize, child: impl IntoElement) -> Tracked {
    Tracked { region: region.min(REGIONS - 1), child: child.into_any_element() }
}

/// Invalidate the last layout of a cached view that is no longer in the tree.
pub fn unmount(region: usize, cx: &mut App) {
    if !MOUNTED.with_borrow_mut(|m| m.get_mut(region).is_some_and(std::mem::take)) {
        return;
    }
    LAID_OUT.with_borrow_mut(|l| l[region] += 1);
    if let Some(cache) = chat() {
        cache.update(cx, |cache, cx| cache.schedule_sweep(cx));
    }
}

fn within<R>(region: usize, f: impl FnOnce() -> R) -> R {
    let outer = REGION.replace(region);
    let out = f();
    REGION.set(outer);
    out
}

impl IntoElement for Tracked {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for Tracked {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, ()) {
        let region = self.region;
        MOUNTED.with_borrow_mut(|m| m[region] = true);
        LAID_OUT.with_borrow_mut(|l| l[region] += 1);
        (within(region, || self.child.request_layout(window, cx)), ())
    }

    fn prepaint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, _: &mut (), window: &mut Window, cx: &mut App) {
        let region = self.region;
        let child = &mut self.child;
        window.with_image_cache(chat().map(gpui::AnyImageCache::from), |window| within(region, || child.prepaint(window, cx)));
    }

    fn paint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, _: &mut (), _: &mut (), window: &mut Window, cx: &mut App) {
        within(self.region, || self.child.paint(window, cx));
    }
}

pub fn next_frame(context: u64, advance: bool) {
    DRAW.set(DRAW.get() + 1);
    if advance {
        FRAME.fetch_add(1, Ordering::Relaxed);
    }
    if CONTEXT.replace(context) != context && context != 0 {
        RECENT.with_borrow_mut(|r| {
            r.retain(|c| *c != context);
            r.push_back(context);
            while r.len() > RECENT_CONTEXTS {
                r.pop_front();
            }
        });
    }
}

fn previous_context() -> Option<u64> {
    let current = CONTEXT.get();
    if current == 0 {
        return None;
    }
    RECENT.with_borrow(|r| r.iter().rev().copied().find(|c| *c != current && *c != 0))
}

fn stays_hot(context: u64, previous: Option<u64>, hot: &mut u64, bytes: u64, budget: u64) -> bool {
    if previous != Some(context) {
        return false;
    }
    *hot += bytes;
    *hot <= budget
}

fn recent_rank(context: u64) -> Option<u64> {
    if context == 0 {
        return None;
    }
    RECENT.with_borrow(|r| r.iter().position(|c| *c == context).map(|i| i as u64 + 1))
}

fn env_mb(name: &str, default: u64) -> u64 {
    std::env::var(name).ok().and_then(|v| v.parse::<u64>().ok()).map_or(default, |mb| mb * 1024 * 1024)
}

fn frame() -> u64 {
    FRAME.load(Ordering::Relaxed)
}

fn settles(context: u64, current: u64, off_screen: bool, img: &Arc<RenderImage>, owners: usize) -> bool {
    (context != current || off_screen) && Arc::strong_count(img) <= owners
}

struct Entry {
    item: ImageCacheItem,
    frame: u64,
    used: Instant,
    context: u64,
    seen: Seen,
    cooled: bool,
}

impl Entry {
    fn new(resource: &Resource, cx: &mut App) -> Self {
        Self {
            item: ImageCacheItem::new(resource, cx),
            frame: frame(),
            used: Instant::now(),
            context: CONTEXT.get(),
            seen: Seen::default(),
            cooled: false,
        }
    }

    fn release(&self, window: Option<&mut Window>, cx: &mut App) -> u64 {
        let Some(Ok(img)) = self.item.get() else { return 0 };
        let released = img.resident_byte_len() + img.encoded_byte_len();
        if !self.cooled {
            cx.drop_image(img, window);
        }
        released
    }
}

pub struct LruImageCache {
    this: WeakEntity<LruImageCache>,
    items: HashMap<u64, Entry>,
    loads: u64,
    sweep_pending: bool,
    released: u64,
    budget: u64,
    recent_extra: u64,
    hot_idle: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Tier {
    Old,
    Recent(u64),
    Fresh,
}

#[derive(Clone, Copy, Debug)]
struct Candidate {
    tier: Tier,
    frame: u64,
    key: u64,
    bytes: u64,
}

impl LruImageCache {
    pub fn new(budget: u64, cx: &mut App) -> Entity<Self> {
        let budget = env_mb("PHX_IMAGE_BUDGET_MB", budget);
        let recent_extra = env_mb("PHX_IMAGE_RECENT_MB", RECENT_EXTRA_BYTES);
        let hot_idle = env_mb("PHX_IMAGE_HOT_MB", 0);
        let e = cx.new(|cx| Self {
            this: cx.weak_entity(),
            items: HashMap::new(),
            loads: 0,
            sweep_pending: false,
            released: 0,
            budget,
            recent_extra,
            hot_idle,
        });
        cx.observe_release(&e, |c, cx| {
            READY.with_borrow_mut(HashSet::clear);
            for (_, e) in c.items.drain() {
                e.release(None, cx);
            }
        })
        .detach();
        e
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn footprint(&self) -> (u64, u64, u64) {
        let current = CONTEXT.get();
        let (mut shown, mut left, mut packed) = (0, 0, 0);
        for e in self.items.values() {
            let Some(Ok(img)) = e.item.get() else { continue };
            let decoded = img.resident_byte_len();
            if e.context == current {
                shown += decoded;
            } else {
                left += decoded;
            }
            packed += img.encoded_byte_len();
        }
        (shown, left, packed)
    }

    // A scroll burst can end before any of its images age out. Keep one timer
    // per cache until a whole grace period passes without another load.
    fn schedule_sweep(&mut self, cx: &mut App) {
        if self.sweep_pending {
            return;
        }
        self.sweep_pending = true;
        let this = self.this.clone();
        let loads = self.loads;
        cx.spawn(async move |cx| {
            cx.background_executor().timer(KEEP_FOR).await;
            let _ = this.update(cx, |cache, cx| {
                cache.sweep_pending = false;
                cache.evict(None, None, cx);
                cache.released += super::lottie::sweep(cx);
                if cache.released >= RECLAIM_BYTES {
                    cache.released = 0;
                    if let Some(reclaim) = gpui::RECLAIM_PAGES.get() {
                        reclaim();
                    }
                }
                if cache.loads != loads {
                    cache.schedule_sweep(cx);
                }
            });
        })
        .detach();
    }

    fn evict(&mut self, protected: Option<u64>, mut window: Option<&mut Window>, cx: &mut App) {
        let mut entries: Vec<Candidate> = Vec::with_capacity(self.items.len());
        let fresh = frame().saturating_sub(KEEP_FRAMES);
        let current = CONTEXT.get();
        let prune_failed = self.items.len() > MAX_FAILED_ITEMS;
        self.items.retain(|key, e| {
            let off = e.seen.left_screen();
            let idle = Some(*key) != protected && (off || e.frame < fresh) && e.used.elapsed() >= KEEP_FOR;
            let result = e.item.get();
            if idle && current == 0 && e.context != 0 && off {
                // Home has no adjacent chat to keep warm. Cancel pending
                // loads too, rather than decoding them into an abandoned view.
                if let Some(Ok(img)) = result {
                    if Arc::strong_count(&img) > 2 {
                        return true;
                    }
                    self.released += img.resident_byte_len() + img.encoded_byte_len();
                    if !e.cooled {
                        cx.drop_image(img, window.as_deref_mut());
                    }
                }
                READY.with_borrow_mut(|ready| ready.remove(key));
                return false;
            }
            match result {
                Some(Ok(img)) => {
                    let tier = if idle && settles(e.context, current, off, &img, 2) {
                        recent_rank(e.context).map_or(Tier::Old, Tier::Recent)
                    } else {
                        Tier::Fresh
                    };
                    // Charge the larger of encoded and decoded sizes even
                    // after upload, so GPU-only entries remain bounded.
                    let bytes = img.byte_len().max(img.encoded_byte_len());
                    entries.push(Candidate { tier, frame: e.frame, key: *key, bytes });
                    true
                }
                Some(Err(_)) => !prune_failed || !idle,
                None => true,
            }
        });
        for key in select_evictions(&mut entries, self.budget, self.recent_extra) {
            READY.with_borrow_mut(|ready| ready.remove(&key));
            if let Some(e) = self.items.remove(&key) {
                self.released += e.release(window.as_deref_mut(), cx);
            }
        }
        let previous = previous_context();
        if self.hot_idle > 0 {
            entries.sort_unstable_by_key(|c| std::cmp::Reverse((c.frame, c.key)));
        }
        let mut hot = 0;
        for c in entries.iter().filter(|c| c.tier != Tier::Fresh) {
            let Some(e) = self.items.get_mut(&c.key) else { continue };
            if e.cooled || stays_hot(e.context, previous, &mut hot, c.bytes, self.hot_idle) {
                continue;
            }
            if let Some(Ok(img)) = e.item.get() {
                // GPUI keeps the original encoded file. Reading as_bytes here
                // would re-decode already uploaded images and pin their pixels.
                self.released += img.discard_decoded_pixels();
                cx.drop_image(img, window.as_deref_mut());
                e.cooled = true;
            }
        }
    }
}

fn select_evictions(entries: &mut [Candidate], budget: u64, recent_extra: u64) -> Vec<u64> {
    let mut used: u64 = entries.iter().map(|c| c.bytes).sum();
    if used <= budget {
        return Vec::new();
    }
    entries.sort_unstable_by_key(|c| (c.tier, c.frame, c.key));
    let mut victims = Vec::new();
    let mut pass = |tier: fn(Tier) -> bool, limit: u64, used: &mut u64| {
        let target = limit * 9 / 10;
        for c in entries.iter().filter(|c| tier(c.tier)) {
            if *used <= target {
                break;
            }
            *used = used.saturating_sub(c.bytes);
            victims.push(c.key);
        }
    };
    pass(|t| t == Tier::Old, budget, &mut used);
    if used > budget + recent_extra {
        pass(|t| matches!(t, Tier::Recent(_)), budget + recent_extra, &mut used);
    }
    victims
}

impl ImageCache for LruImageCache {
    fn load(&mut self, resource: &Resource, window: &mut Window, cx: &mut App) -> Option<Result<Arc<RenderImage>, ImageCacheError>> {
        self.loads += 1;
        let now = frame();
        let key = hash(resource);
        let inserted = !self.items.contains_key(&key);
        let context = CONTEXT.get();
        let entry = self.items.entry(key).or_insert_with(|| Entry::new(resource, cx));
        entry.seen.mark();
        entry.frame = now;
        entry.used = Instant::now();
        entry.context = context;
        entry.cooled = false;
        let out = entry.item.use_image(window);
        if matches!(out, Some(Ok(_))) {
            READY.with_borrow_mut(|r| r.insert(key));
        }
        if inserted || self.loads.is_multiple_of(SWEEP_EVERY) {
            self.evict(Some(key), Some(window), cx);
        }
        self.schedule_sweep(cx);
        out
    }
}

pub fn ready(url: &SharedString) -> bool {
    let key = hash(&Resource::Uri(gpui::SharedUri::from(url.clone())));
    READY.with_borrow(|r| r.contains(&key))
}

struct SharedCache(#[allow(dead_code)] Entity<LruImageCache>);
impl Global for SharedCache {}

thread_local! {
    static SHARED: RefCell<Option<WeakEntity<LruImageCache>>> = const { RefCell::new(None) };
}

pub fn init(cx: &mut App) {
    let c = LruImageCache::new(BUDGET_BYTES, cx);
    SHARED.with_borrow_mut(|s| *s = Some(c.downgrade()));
    cx.set_global(SharedCache(c));
}

pub fn chat() -> Option<Entity<LruImageCache>> {
    SHARED.with_borrow(|s| s.as_ref()?.upgrade())
}

pub fn cached(image: gpui::Img) -> gpui::Img {
    match chat() {
        Some(cache) => image.image_cache(&cache),
        None => image,
    }
}

pub fn scope(child: impl IntoElement) -> AnyElement {
    match chat() {
        Some(cache) => gpui::image_cache(cache).size_full().child(child).into_any_element(),
        None => child.into_any_element(),
    }
}

pub fn deferred(child: impl IntoElement) -> gpui::Deferred {
    match chat() {
        Some(cache) => gpui::deferred(gpui::image_cache(cache).child(child)),
        None => gpui::deferred(child),
    }
}

pub fn deferred_full(child: impl IntoElement) -> gpui::Deferred {
    match chat() {
        Some(cache) => gpui::deferred(gpui::image_cache(cache).absolute().top_0().left_0().size_full().child(child)),
        None => gpui::deferred(child),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(tier: Tier, frame: u64, key: u64, bytes: u64) -> Candidate {
        Candidate { tier, frame, key, bytes }
    }

    #[test]
    fn only_the_previous_channel_keeps_decoded_images_when_idle() {
        let mut hot = 0;
        assert!(stays_hot(7, Some(7), &mut hot, 10, 25));
        assert!(stays_hot(7, Some(7), &mut hot, 10, 25));
        assert!(!stays_hot(7, Some(7), &mut hot, 10, 25));
        let mut hot = 0;
        assert!(!stays_hot(8, Some(7), &mut hot, 1, 25));
        assert!(!stays_hot(8, None, &mut hot, 1, 25));
        assert_eq!(hot, 0);
    }

    #[test]
    fn evicts_oldest_first_when_over_budget() {
        let mut e = vec![c(Tier::Old, 1, 10, 50), c(Tier::Old, 2, 20, 50), c(Tier::Old, 3, 30, 50)];
        assert_eq!(select_evictions(&mut e, 100, 0), vec![10, 20]);
    }

    fn raster() -> Resource {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../phoenix-app/assets/icon.png").into()
    }

    #[gpui::test]
    fn idle_sweep_reclaims_offscreen_pixels_without_another_load(cx: &mut gpui::TestAppContext) {
        let cache = cx.update(|cx| LruImageCache::new(0, cx));
        cache.update(cx, |cache, cx| {
            cache.budget = 1024 * 1024;
            cache.recent_extra = 0;
            for key in 0..8 {
                let mut entry = Entry::new(&raster(), cx);
                entry.used -= KEEP_FOR;
                within(if key == 0 { 1 } else { 2 }, || entry.seen.mark());
                cache.items.insert(key, entry);
            }
            LAID_OUT.with_borrow_mut(|l| l[2] += 1);
            cache.schedule_sweep(cx);
        });
        cx.run_until_parked();
        cx.update(|cx| assert_eq!(cache.read(cx).footprint().0, 8 * 1024 * 1024));
        cx.executor().advance_clock(KEEP_FOR);
        cx.run_until_parked();
        cx.update(|cx| {
            let cache = cache.read(cx);
            assert_eq!(cache.footprint().0, 1024 * 1024);
            assert_eq!(cache.len(), 1);
            assert!(cache.items.contains_key(&0));
        });
    }

    #[gpui::test]
    fn later_load_gets_its_own_grace_period_then_keeps_only_original_bytes(cx: &mut gpui::TestAppContext) {
        let executor = cx.executor();
        let window = cx.add_empty_window();
        let resource = raster();
        let key = hash(&resource);
        let cache = window.update(|_, cx| {
            let cache = LruImageCache::new(BUDGET_BYTES, cx);
            cache.update(cx, |cache, cx| {
                cache.budget = BUDGET_BYTES;
                cache.items.insert(key, Entry::new(&resource, cx));
                cache.schedule_sweep(cx);
            });
            cache
        });
        window.run_until_parked();
        executor.advance_clock(KEEP_FOR / 2);
        struct LayoutProbe(Entity<LruImageCache>);
        impl gpui::Render for LayoutProbe {
            fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
                let cache = self.0.clone();
                tracked(1, gpui::canvas(
                    move |_, window, cx| cache.update(cx, |cache, cx| {
                        assert!(matches!(cache.load(&raster(), window, cx), Some(Ok(_))));
                    }),
                    |_, _, _, _| {},
                ).size_full())
            }
        }
        let probe = window.update(|_, cx| cx.new(|_| LayoutProbe(cache.clone())));
        let space = gpui::AvailableSpace::Definite(gpui::px(100.));
        window.draw(gpui::Point::default(), gpui::size(space, space), |_, _| gpui::div().child(probe.clone()));
        LAID_OUT.with_borrow_mut(|l| l[1] += 1);
        executor.advance_clock(KEEP_FOR / 2);
        window.run_until_parked();
        let encoded = window.update(|_, cx| cache.update(cx, |cache, _| {
            let (decoded, _, encoded) = cache.footprint();
            assert_eq!(decoded, 1024 * 1024);
            assert!(encoded > 0);
            cache.items.get_mut(&key).unwrap().used -= KEEP_FOR;
            encoded
        }));
        executor.advance_clock(KEEP_FOR);
        window.run_until_parked();
        window.draw(gpui::Point::default(), gpui::size(space, space), |_, _| gpui::div().child(probe));
        window.update(|_, cx| {
            let cache = cache.read(cx);
            assert_eq!(cache.footprint(), (0, 0, encoded), "layout must not decode");
            let img = cache.items[&key].item.get().unwrap().unwrap();
            assert_eq!(img.as_bytes(0).unwrap().len(), 1024 * 1024);
        });
    }

    #[gpui::test]
    fn returning_home_releases_chat_media_even_without_full_frames(cx: &mut gpui::TestAppContext) {
        cx.update(init);
        let cache = chat().unwrap();
        let region = 4;
        let executor = cx.executor();
        let window = cx.add_empty_window();
        for channel in 1..=12 {
            next_frame(channel, false);
            let space = gpui::AvailableSpace::Definite(gpui::px(100.));
            window.draw(gpui::Point::default(), gpui::size(space, space), |_, _| tracked(region, gpui::div()));
            window.update(|_, cx| cache.update(cx, |cache, cx| {
                for key in [channel, 100] {
                    let mut entry = Entry::new(&raster(), cx);
                    within(if key == 100 { 1 } else { region }, || entry.seen.mark());
                    entry.used -= KEEP_FOR;
                    cache.items.insert(key, entry);
                    READY.with_borrow_mut(|ready| ready.insert(key));
                }
            }));
            next_frame(0, false);
            window.update(|_, cx| unmount(region, cx));
            window.run_until_parked();
            executor.advance_clock(KEEP_FOR);
            window.run_until_parked();
            window.update(|_, cx| {
                let cache = cache.read(cx);
                assert_eq!(cache.footprint().1, 1024 * 1024);
                assert_eq!(cache.len(), 1);
                assert!(cache.items.contains_key(&100), "cached rail must survive");
                assert!(!READY.with_borrow(|ready| ready.contains(&channel)));
            });
        }
    }

    #[test]
    fn never_evicts_fresh_images() {
        let mut e = vec![c(Tier::Fresh, 100, 1, 60), c(Tier::Fresh, 101, 2, 60), c(Tier::Fresh, 102, 3, 60)];
        assert!(select_evictions(&mut e, 100, 0).is_empty());
        let mut e = vec![c(Tier::Old, 90, 1, 60), c(Tier::Fresh, 101, 2, 60), c(Tier::Fresh, 102, 3, 60)];
        assert_eq!(select_evictions(&mut e, 100, 0), vec![1]);
    }

    #[test]
    fn keeps_recent_channels_within_their_extra_budget() {
        let mut e = vec![c(Tier::Recent(1), 1, 1, 60), c(Tier::Old, 5, 2, 60), c(Tier::Recent(2), 2, 3, 60)];
        assert_eq!(select_evictions(&mut e, 100, 100), vec![2]);
        let mut e = vec![c(Tier::Recent(1), 1, 1, 60), c(Tier::Recent(2), 2, 3, 60), c(Tier::Recent(3), 3, 4, 60)];
        assert_eq!(select_evictions(&mut e, 50, 50), vec![1, 3]);
    }

    #[test]
    fn images_still_drawn_or_of_the_open_channel_never_settle() {
        let img = Arc::new(RenderImage::new(vec![image::Frame::new(image::RgbaImage::new(2, 2))]));
        let cache_copy = img.clone();
        assert!(settles(7, 9, false, &cache_copy, 2));
        assert!(!settles(9, 9, false, &cache_copy, 2));
        assert!(settles(9, 9, true, &cache_copy, 2));
        let painter = img.clone();
        assert!(!settles(7, 9, false, &cache_copy, 2));
        assert!(!settles(9, 9, true, &cache_copy, 2));
        drop(painter);
        assert!(settles(7, 9, false, &cache_copy, 2));
    }

    #[test]
    fn an_image_leaves_the_screen_once_its_region_lays_out_without_it() {
        let laid = |n: u64| move |_: usize| n;
        let s = Seen::default().load(2, 5, 10);
        assert!(!s.off_screen(laid(5)));
        assert!(s.off_screen(laid(6)));
        assert!(!s.load(2, 6, 11).off_screen(laid(6)));
    }

    #[test]
    fn an_image_also_drawn_outside_a_region_never_leaves_the_screen_by_layout() {
        let laid = |_: usize| 99;
        let root = Seen::default().load(0, 0, 10);
        assert!(!root.off_screen(laid));
        assert!(!root.load(3, 4, 10).off_screen(laid));
        assert!(!Seen::default().load(3, 4, 10).load(0, 0, 10).off_screen(laid));
        assert!(root.load(3, 4, 11).off_screen(laid));
    }

    #[test]
    fn keeps_everything_under_budget() {
        let mut e = vec![c(Tier::Old, 1, 10, 40), c(Tier::Old, 2, 20, 40)];
        assert!(select_evictions(&mut e, 100, 0).is_empty());
    }
}
