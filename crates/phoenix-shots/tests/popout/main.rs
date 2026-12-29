mod chat;
mod header;
mod keys;
mod profile;
mod unreads;

use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};

use gpui::{Bounds, Modifiers, Pixels, Point, TestAppContext, VisualTestContext, WindowHandle, point, px};

use phoenix_app::{
    app::PhoenixApp,
    backend::*,
    mock::MockBackend,
    model::{ChannelKind, Id, Message},
    ui::{
        home::data::{NavReply, NavRequest},
        inbox_unreads::{Entry, Kind},
    },
};

struct Probe {
    mock: MockBackend,
    acks: AtomicUsize,
    leaves: AtomicUsize,
    searches: AtomicUsize,
    unreads: Mutex<Vec<Entry>>,
}

impl Probe {
    fn ack(&self) {
        self.acks.fetch_add(1, Ordering::SeqCst);
    }
}

impl Backend for Probe {
    fn set_event_sink(&self, sink: EventSink) {
        self.mock.set_event_sink(sink)
    }
    fn login(&self, creds: Credentials) -> BoxFuture<ReadyData> {
        self.mock.login(creds)
    }
    fn select_guild(&self, guild: Option<Id>) -> BoxFuture<()> {
        self.mock.select_guild(guild)
    }
    fn select_channel(&self, channel: Id) -> BoxFuture<()> {
        self.ack();
        self.mock.select_channel(channel)
    }
    fn load_messages(&self, channel: Id, before: Option<Id>, limit: u32) -> BoxFuture<Vec<Message>> {
        self.mock.load_messages(channel, before, limit)
    }
    fn load_messages_at(&self, channel: Id, _at: HistoryAt, limit: u32) -> BoxFuture<Vec<Message>> {
        self.mock.load_messages(channel, None, limit)
    }
    fn send_message(&self, channel: Id, content: String, reply_to: Option<Id>) -> BoxFuture<Message> {
        self.mock.send_message(channel, content, reply_to)
    }
    fn edit_message(&self, channel: Id, id: Id, content: String) -> BoxFuture<Message> {
        self.mock.edit_message(channel, id, content)
    }
    fn trigger_typing(&self, channel: Id) -> BoxFuture<()> {
        self.mock.trigger_typing(channel)
    }
    fn join_voice(&self, channel: Option<Id>) -> BoxFuture<()> {
        if channel.is_none() {
            self.leaves.fetch_add(1, Ordering::SeqCst);
        }
        self.mock.join_voice(channel)
    }
    fn delete_message(&self, channel: Id, id: Id) -> BoxFuture<()> {
        self.mock.delete_message(channel, id)
    }
    fn mark_unread(&self, channel: Id, last_read: Id) -> BoxFuture<()> {
        self.ack();
        self.mock.mark_unread(channel, last_read)
    }
    fn nav(&self, req: NavRequest) -> BoxFuture<NavReply> {
        if matches!(req, NavRequest::AckChannel(_) | NavRequest::AckGuilds(_)) {
            self.ack();
        }
        self.mock.nav(req)
    }
    fn parity(&self, req: phoenix_app::commands::ParityRequest) -> BoxFuture<phoenix_app::commands::ParityReply> {
        self.mock.parity(req)
    }
    fn search_messages(&self, _req: phoenix_app::ui::search::SearchRequest) -> BoxFuture<phoenix_app::ui::search::SearchPage> {
        let indexing = (self.searches.fetch_add(1, Ordering::SeqCst) == 0).then_some(2.0);
        Box::pin(async move { Ok(phoenix_app::ui::search::SearchPage { indexing, ..Default::default() }) })
    }
    fn load_pins(&self, channel: Id) -> BoxFuture<Vec<Message>> {
        self.mock.load_pins(channel)
    }
    fn inbox_unreads(&self, _guild_order: &[Id]) -> Vec<Entry> {
        self.unreads.lock().unwrap().clone()
    }
}

struct Harness {
    window: WindowHandle<PhoenixApp>,
    vcx: VisualTestContext,
    probe: Arc<Probe>,
    channels: Vec<Id>,
}

fn setup(cx: &mut TestAppContext) -> Harness {
    let probe = Arc::new(Probe { mock: MockBackend::synchronous(), acks: AtomicUsize::new(0), leaves: AtomicUsize::new(0), searches: AtomicUsize::new(0), unreads: Mutex::new(Vec::new()) });
    let ready = futures::executor::block_on(probe.mock.login(Credentials::Token("x".into()))).unwrap();
    cx.update(gpui_component::init);
    let backend: Arc<dyn Backend> = probe.clone();
    let window = cx.add_window(|w, cx| PhoenixApp::new(backend, w, cx));
    let mut channels = Vec::new();
    window
        .update(cx, |app, _, cx| {
            app.apply_ready(ready, cx);
            let g = app.guilds[0].id;
            app.select_guild(Some(g), cx);
            channels = app.guild_channels[&g].iter().copied().filter(|c| app.channels[c].kind == ChannelKind::Text).collect();
            app.select_channel(channels[0], cx);
        })
        .unwrap();
    let vcx = VisualTestContext::from_window(window.into(), cx);
    vcx.run_until_parked();
    probe.acks.store(0, Ordering::SeqCst);
    Harness { window, vcx, probe, channels }
}

impl Harness {
    fn act(&mut self, f: impl FnOnce(&mut PhoenixApp, &mut gpui::Window, &mut gpui::Context<PhoenixApp>)) {
        self.window.update(&mut self.vcx, f).unwrap();
        self.vcx.run_until_parked();
    }

    fn read<T>(&mut self, f: impl FnOnce(&PhoenixApp) -> T) -> T {
        self.window.update(&mut self.vcx, |a, _, _| f(a)).unwrap()
    }

    fn bounds(&mut self, selector: &'static str) -> Bounds<Pixels> {
        self.vcx.debug_bounds(selector).unwrap_or_else(|| panic!("{selector} not drawn"))
    }

    fn device(&mut self, at: Point<Pixels>) -> Point<Pixels> {
        let k = self.vcx.update(|w, _| w.page_zoom());
        point(at.x * k, at.y * k)
    }

    fn click(&mut self, at: Point<Pixels>) {
        let at = self.device(at);
        self.vcx.simulate_mouse_move(at, None::<gpui::MouseButton>, Modifiers::none());
        self.vcx.run_until_parked();
        self.vcx.simulate_click(at, Modifiers::none());
        self.vcx.run_until_parked();
    }

    fn click_outside(&mut self) {
        let vp = self.vcx.update(|w, _| w.viewport_size());
        self.click(point(px(30.), vp.height - px(30.)));
    }

    fn press_inside(&mut self, selector: &'static str, is_open: fn(&PhoenixApp) -> bool) {
        let pop = self.bounds(selector);
        let at = self.device(header_point(pop));
        let vp = self.vcx.update(|w, _| w.viewport_size());
        self.vcx.simulate_mouse_move(at, None::<gpui::MouseButton>, Modifiers::none());
        self.vcx.run_until_parked();
        self.vcx.simulate_mouse_down(at, gpui::MouseButton::Left, Modifiers::none());
        self.vcx.run_until_parked();
        let after_down = self.read(is_open);
        self.vcx.simulate_mouse_up(at, gpui::MouseButton::Left, Modifiers::none());
        self.vcx.run_until_parked();
        let after_up = self.read(is_open);
        assert!(
            after_down && after_up,
            "press inside {selector} closed it: popout {pop:?}, press {at:?}, viewport {vp:?}, open after down {after_down}, after up {after_up}"
        );
    }

    fn escape(&mut self) {
        self.act(|a, w, cx| a.on_escape(&phoenix_app::app::Escape, w, cx));
    }

    fn acks(&self) -> usize {
        self.probe.acks.load(Ordering::SeqCst)
    }
}

fn header_point(b: Bounds<Pixels>) -> Point<Pixels> {
    b.origin + point(px(30.), px(24.))
}

fn keyed(cx: &mut TestAppContext) -> Harness {
    let mut h = setup(cx);
    h.vcx.update(|_, cx| phoenix_app::app::bind_keys(cx));
    h.act(|a, w, cx| a.composer.update(cx, |s, cx| s.focus(w, cx)));
    h
}

impl Harness {
    fn ask<T>(&mut self, f: impl FnOnce(&mut PhoenixApp, &mut gpui::Window, &mut gpui::Context<PhoenixApp>) -> T) -> T {
        let out = self.window.update(&mut self.vcx, f).unwrap();
        self.vcx.run_until_parked();
        out
    }

    fn keys(&mut self, keys: &str) {
        self.vcx.simulate_keystrokes(keys);
        self.vcx.run_until_parked();
    }

    fn make_unread(&mut self) {
        self.act(|a, _, _| {
            let ch = a.sel.channel.unwrap();
            let c = a.channels.get_mut(&ch).unwrap();
            c.unread = true;
            c.muted = false;
        });
    }
}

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
