use crate::ui::chat::state::ChatActionsHost;
use phoenix_chat_ui::uploads::ChatStateHost;
use gpui::{AnyElement, Context, Entity, SharedString, Window, prelude::*};
use gpui_component::input::{InputEvent, InputState};

use crate::{
    actions::{ActionReply, ActionRequest},
    app::PhoenixApp,
    model::{ChannelKind, Id},
};

pub use phoenix_chat_ui::state::CreateThread;
pub use phoenix_forum_ui::thread_create::{ThreadCreateHost, default_thread_name, panel};

impl ThreadCreateHost for PhoenixApp {
    fn active_thread_form(&self) -> Option<&CreateThread> {
        PhoenixApp::active_thread_form(self)
    }

    fn toggle_thread_private(&mut self) {
        if let Some(s) = self.chat.create_thread.as_mut() {
            s.private = !s.private;
        }
    }

    fn close_create_thread(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        PhoenixApp::close_create_thread(self, window, cx);
    }

    fn thread_source_preview(&self, channel: Id, msg: Id, cx: &mut Context<Self>) -> Option<AnyElement> {
        let entry = self.messages.get(&channel)?;
        let i = entry.index_of(msg)?;
        let entity = cx.entity();
        Some(crate::ui::chat::message(self, &entity, &entry.msgs[i], &entry.rendered[i], entry, cx).into_any_element())
    }
}

impl PhoenixApp {
    pub(crate) fn active_thread_form(&self) -> Option<&CreateThread> {
        self.chat.create_thread.as_ref().filter(|form| self.sel.channel == Some(form.channel))
    }

    pub fn thread_form_open(&self) -> bool {
        self.active_thread_form().is_some()
    }

    pub fn open_create_thread(&mut self, channel: Id, window: &mut Window, cx: &mut Context<Self>) {
        if self.sel.channel != Some(channel)
            || !self.channels.get(&channel).is_some_and(|c| c.guild.is_some() && matches!(c.kind, ChannelKind::Text | ChannelKind::Announcement))
        {
            return;
        }
        let name = cx.new(|cx| InputState::new(window, cx).placeholder(crate::t!("thread.name_placeholder")));
        let starter = cx.new(|cx| InputState::new(window, cx).placeholder(crate::t!("thread.starter_placeholder")));
        let mut subs = Vec::new();
        for input in [&name, &starter] {
            subs.push(cx.subscribe_in(input, window, |this, _, ev: &InputEvent, window, cx| {
                if let InputEvent::PressEnter { shift: false, .. } = ev {
                    this.submit_create_thread(window, cx);
                }
            }));
        }
        starter.update(cx, |s, cx| s.focus(window, cx));
        self.drop_thread_panel();
        self.parity.threads_open = false;
        self.chat.create_thread = Some(CreateThread { channel, name, starter, private: false, source: None, _subs: subs });
        cx.notify();
    }

    pub fn open_create_thread_from(&mut self, channel: Id, msg: Id, window: &mut Window, cx: &mut Context<Self>) {
        self.chat.menu = None;
        let Some(m) = self.messages.get(&channel).and_then(|x| x.msgs.iter().find(|m| m.id == msg)) else { return };
        if crate::ui::chat::pending::is_local(m) {
            return;
        }
        let poll = crate::commands::store::get(m.id).and_then(|x| x.poll.as_ref().map(|p| p.question.clone()));
        let default = default_thread_name(&m.content, m.embeds.first().and_then(|e| e.title.as_deref()), poll.as_deref());
        self.open_create_thread(channel, window, cx);
        let ph: SharedString = if default.is_empty() { crate::t!("thread.default_name") } else { default.clone().into() };
        let input = self.chat.create_thread.as_mut().filter(|s| s.channel == channel).map(|s| {
            s.source = Some((msg, default));
            s.name.clone()
        });
        if let Some(input) = input {
            input.update(cx, |i, cx| i.set_placeholder(ph, window, cx));
        }
        cx.notify();
    }

    pub fn close_create_thread(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.chat.create_thread = None;
        self.focus_chat_composer(window, cx);
        cx.notify();
    }

    fn submit_create_thread(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.active_thread_form() else { return };
        let form = s.name.clone();
        let (channel, private) = (s.channel, s.private);
        let name = s.name.read(cx).value().trim().to_string();
        let starter = s.starter.read(cx).value().trim().to_string();
        if let Some((msg, default)) = s.source.clone() {
            let handle = window.window_handle();
            let name = if !name.is_empty() { name } else if !default.is_empty() { default } else { crate::t!("thread.default_name").to_string() };
            let thread_name = name.clone();
            self.action(ActionRequest::CreateThread { channel, msg, name }, cx, move |a, r, cx| match r {
                Ok(ActionReply::Channel(id)) => {
                    a.attach_thread_to_message(channel, msg, crate::model::ThreadRef { id, name: thread_name.clone().into(), message_count: 0 }, cx);
                    a.messages.entry(id).or_default();
                    a.show_created_thread(&form, id, thread_name, handle, cx);
                    if !starter.is_empty() {
                        let fut = a.backend.send_message(id, starter, None);
                        cx.spawn(async move |this, cx| {
                            match fut.await {
                                Ok(m) => {
                                    let _ = this.update(cx, |this, cx| this.append_message(m, cx));
                                }
                                Err(e) => {
                                    let _ = this.update(cx, |this, cx| this.parity_toast(e.0, cx));
                                }
                            }
                        })
                        .detach();
                    }
                }
                Ok(_) => {}
                Err(e) => a.parity_toast(e.0, cx),
            });
            return;
        }
        let name = if name.is_empty() { starter.chars().take(40).collect() } else { name };
        if name.is_empty() {
            return;
        }
        let announcement = self.channels.get(&channel).is_some_and(|c| c.kind == ChannelKind::Announcement);
        let handle = window.window_handle();
        let thread_name = name.clone();
        self.action(ActionRequest::CreateStandaloneThread { channel, name, private, announcement }, cx, move |a, r, cx| match r {
            Ok(ActionReply::Channel(id)) => {
                a.messages.entry(id).or_default();
                a.show_created_thread(&form, id, thread_name, handle, cx);
                if !starter.is_empty() {
                    let fut = a.backend.send_message(id, starter, None);
                    cx.spawn(async move |this, cx| {
                        match fut.await {
                            Ok(m) => {
                                let _ = this.update(cx, |this, cx| this.append_message(m, cx));
                            }
                            Err(e) => {
                                let _ = this.update(cx, |this, cx| this.parity_toast(e.0, cx));
                            }
                        }
                    })
                    .detach();
                }
            }
            Ok(_) => {}
            Err(e) => a.parity_toast(e.0, cx),
        });
    }

    fn show_created_thread(&self, form: &Entity<InputState>, id: Id, name: String, handle: gpui::AnyWindowHandle, cx: &mut Context<Self>) {
        let entity = cx.entity();
        let form = form.clone();
        cx.defer(move |cx| {
            let _ = handle.update(cx, |_, window, cx| {
                entity.update(cx, |app, cx| {
                    if app.active_thread_form().is_some_and(|current| current.name == form) {
                        app.open_thread(crate::model::ThreadRef { id, name: name.into(), message_count: 0 }, window, cx);
                    }
                })
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use crate::{
        app::PhoenixApp,
        backend::{Backend, Credentials},
        mock::MockBackend,
        model::{ChannelKind, Id, Message},
    };

    #[gpui::test]
    fn creating_a_thread_keeps_the_starter_message_in_the_side_panel(cx: &mut gpui::TestAppContext) {
        let backend = Arc::new(MockBackend::synchronous());
        let ready = futures::executor::block_on(backend.login(Credentials::Token("x".into()))).unwrap();
        cx.update(gpui_component::init);
        let window = cx.add_window(|w, cx| PhoenixApp::new(backend.clone(), w, cx));
        let ch = window
            .update(cx, |app, _, cx| {
                app.apply_ready(ready, cx);
                let g = app.guilds[0].id;
                app.select_guild(Some(g), cx);
                let ch = app.guild_channels[&g].iter().copied().find(|c| app.channels[c].kind == ChannelKind::Text).unwrap();
                app.select_channel(ch, cx);
                ch
            })
            .unwrap();
        cx.run_until_parked();
        let src = window
            .update(cx, |app, window, cx| {
                let src = app.messages[&ch].msgs.last().unwrap().id;
                app.open_create_thread_from(ch, src, window, cx);
                let form = app.chat.create_thread.as_ref().unwrap();
                let (name, starter) = (form.name.clone(), form.starter.clone());
                name.update(cx, |i, cx| i.set_value("Plan", window, cx));
                starter.update(cx, |i, cx| i.set_value("First reply", window, cx));
                app.submit_create_thread(window, cx);
                src
            })
            .unwrap();
        cx.run_until_parked();
        window
            .update(cx, |app, _, cx| {
                assert_eq!(app.chat.thread.as_ref().map(|t| t.thread.id), Some(src));
                let entry = app.messages.get(&src).expect("thread messages entry");
                assert!(entry.loaded_once);
                assert!(entry.msgs.iter().any(|m| m.content.as_ref() == "First reply"));
                let trigger = Message { id: src, channel: src, content: "Trigger".into(), ..Default::default() };
                app.insert_history(src, vec![trigger], false, cx);
                let entry = app.messages.get(&src).expect("thread messages entry after reload");
                assert_eq!(entry.msgs.first().map(|m| m.content.as_ref()), Some("Trigger"));
                assert_eq!(entry.msgs.last().map(|m| m.content.as_ref()), Some("First reply"));
                assert_eq!(entry.msgs.iter().filter(|m| m.content.as_ref() == "First reply").count(), 1);
                app.messages.remove(&src);
                let late = Message { id: Id(u64::MAX - 1), channel: src, content: "Late reply".into(), ..Default::default() };
                app.append_message(late, cx);
                assert!(app.messages.get(&src).is_some_and(|e| e.msgs.iter().any(|m| m.content.as_ref() == "Late reply")));
            })
            .unwrap();
    }
}
