use std::rc::Rc;

use gpui::{App, Context};

use super::{ActionRequest, open_modal, pins};
use crate::{
    app::PhoenixApp,
    model::{ChannelKind, Id},
    ui::{
        context_menu::MenuItem,
        modals::{Field, Form, Modal, server_settings},
    },
};

pub use phoenix_backend::reducers::channel_order::{ChannelSlot, Dest, category_move, category_order, move_entries};

pub use phoenix_actions::channel::{guild_slots, move_category, move_channel};

pub fn category_move_item(app: &PhoenixApp, e: &Ent, guild: Id, cat: Id) -> Option<MenuItem> {
    let cats = category_order(&guild_slots(app, guild));
    if cats.len() < 2 {
        return None;
    }
    let first = cats.first().is_some_and(|c| c.0 == cat);
    let last = cats.last().is_some_and(|c| c.0 == cat);
    let place = |key: &str, at_end: bool, disabled: bool| {
        if disabled {
            MenuItem::disabled(crate::t!(key), None)
        } else {
            item(e, crate::t!(key), move |a, cx| move_category(a, guild, cat, at_end, cx))
        }
    };
    Some(MenuItem::submenu(crate::t!("menu.move_to"), vec![place("menu.move_first", false, first), place("menu.move_last", true, last)]))
}

impl PhoenixApp {
    pub fn open_clone_channel(&mut self, guild: Id, channel: Id, cx: &mut Context<Self>) {
        let name = self.channels.get(&channel).map(|c| c.name.to_string()).unwrap_or_default();
        open_modal(
            Modal::Form(Form {
                title: crate::t!("menu.clone_channel"),
                subtitle: Some(crate::t!("clone.subtitle", name = name)),
                fields: vec![Field::new(crate::t!("clone.name"), gpui::SharedString::default(), name.clone())],
                choices: Vec::new(),
                choice: None,
                check: None,
                submit: crate::t!("clone.create"),
                danger: false,
                preview: None,
                width: 440.,
                on_submit: Rc::new(move |a, v, _, cx| {
                    let name = v.into_iter().next().unwrap_or_default();
                    a.action(ActionRequest::CloneChannel { guild, channel, name }, cx, |a, r, cx| match r {
                        Ok(_) => a.parity_toast(crate::t!("clone.done"), cx),
                        Err(e) => a.parity_toast(e.0, cx),
                    });
                }),
            }),
            None,
        );
        cx.notify();
    }

    pub fn open_server_settings(&mut self, guild: Id, section: usize, cx: &mut Context<Self>) {
        if !self.guilds.iter().any(|g| g.id == guild) {
            return;
        }
        self.nav.guild_menu = false;
        let Some(section) = server_settings::available_section(self, guild, section) else { return };
        if !crate::actions::with_modal(|m| matches!(m, Some(Modal::ServerSettings(s)) if s.guild == guild)) {
            crate::ui::server_pages::forget_data(guild);
        }
        server_settings::members_page::suspend();
        open_modal(Modal::ServerSettings(Box::new(server_settings::State::new(guild, section))), None);
        server_settings::load(self, cx);
        cx.notify();
    }

    pub fn open_role_settings(&mut self, guild: Id, role: u64, cx: &mut Context<Self>) {
        self.open_server_settings(guild, server_settings::section_index("menu.gs.roles"), cx);
        let loaded = server_settings::with_state(|s| {
            s.pending_role = Some(role);
            s.data.contains_key("roles")
        });
        if loaded == Some(true) {
            server_settings::with_state(|s| s.pending_role = None);
            server_settings::roles::open_role(role, self, cx);
        }
    }
}

type Ent = gpui::Entity<PhoenixApp>;

fn item(e: &Ent, label: gpui::SharedString, f: impl Fn(&mut PhoenixApp, &mut Context<PhoenixApp>) + 'static) -> MenuItem {
    let e = e.clone();
    MenuItem::action(label, None, move |_, _, cx: &mut App| e.update(cx, |a, cx| f(a, cx)))
}

pub fn move_to_item(app: &PhoenixApp, e: &Ent, guild: Id, channel: Id) -> MenuItem {
    let cur = app.channels.get(&channel).and_then(|c| c.parent);
    let mut cats: Vec<MenuItem> = app
        .guild_channels
        .get(&guild)
        .into_iter()
        .flatten()
        .filter_map(|id| app.channels.get(id))
        .filter(|c| c.kind == ChannelKind::Category && Some(c.id) != cur)
        .map(|c| {
            let cat = c.id;
            item(e, c.name.clone(), move |a, cx| move_channel(a, guild, channel, Dest::Category(Some(cat)), cx))
        })
        .collect();
    if cur.is_some() {
        cats.insert(0, item(e, crate::t!("move.no_category"), move |a, cx| move_channel(a, guild, channel, Dest::Category(None), cx)));
    }
    if cats.is_empty() {
        cats.push(MenuItem::action(crate::t!("menu.apps_none"), None, |_, _, _| {}));
    }
    MenuItem::submenu(
        crate::t!("menu.move_to"),
        vec![
            MenuItem::submenu(crate::t!("menu.move_category"), cats),
            MenuItem::Separator,
            item(e, crate::t!("menu.move_first"), move |a, cx| move_channel(a, guild, channel, Dest::First, cx)),
            item(e, crate::t!("menu.move_last"), move |a, cx| move_channel(a, guild, channel, Dest::Last, cx)),
        ],
    )
}

pub fn pin_item(e: &Ent, channel: Id, dm: bool) -> MenuItem {
    let on = pins::is_pinned(channel);
    let key = match (dm, on) {
        (true, false) => "menu.pin_dm",
        (true, true) => "menu.unpin_dm",
        (false, false) => "menu.pin_channel",
        (false, true) => "menu.unpin_channel",
    };
    item(e, crate::t!(key), move |a, cx| a.toggle_channel_pin(channel, cx))
}

pub fn favorite_item(app: &PhoenixApp, e: &Ent, channel: Id) -> MenuItem {
    let fav = crate::ui::favorites::data(app);
    let current = fav.get(channel.0).map(|f| f.parent_id).map(|p| (p != 0 && fav.get(p).is_some_and(|c| c.is_category())).then_some(p));
    let cats: Vec<(u64, gpui::SharedString)> = fav.categories().into_iter().map(|(id, n)| (id, gpui::SharedString::from(n.to_owned()))).collect();
    let row = |label: gpui::SharedString, parent: Option<u64>| {
        let e = e.clone();
        let on = current == Some(parent);
        MenuItem::check(label, on, move |_, _, cx: &mut App| {
            e.update(cx, |a, cx| match (on, current) {
                (true, _) => {
                    crate::ui::favorites::remove(a, channel, cx);
                    a.parity_toast(crate::t!("fav.removed"), cx)
                }
                (false, Some(_)) => crate::ui::favorites::move_to(a, channel, parent, cx),
                (false, None) => crate::ui::favorites::add(a, channel, parent, cx),
            })
        })
    };
    let mut items = vec![row(crate::t!("menu.favorites"), None)];
    for (id, name) in cats {
        items.push(row(name, Some(id)));
    }
    MenuItem::submenu_with_icon(crate::t!("menu.favorite"), "star", items)
}

pub fn server_settings_item(app: &PhoenixApp, e: &Ent, guild: Id) -> MenuItem {
    let items = server_settings::SECTIONS.iter().enumerate().filter(|(_, key)| server_settings::visible(app, guild, key))
        .map(|(section, key)| item(e, server_settings::section_label(key), move |app, cx| {
            if server_settings::opens_app_directory(section) {
                server_settings::open_app_directory(cx);
            } else {
                app.open_server_settings(guild, section, cx);
            }
        }))
        .collect();
    let entity = e.clone();
    MenuItem::Submenu {
        label: crate::t!("menu.server_settings"),
        items,
        icon: None,
        subtext: None,
        danger: false,
        on_click: Some(std::rc::Rc::new(move |_, window, cx| {
            entity.update(cx, |app, cx| app.open_server_settings(guild, 0, cx));
            window.refresh();
        })),
    }
}

pub fn show_all_item(app: &PhoenixApp, e: &Ent, guild: Id) -> Option<MenuItem> {
    if !app.backend.guild_features(guild).iter().any(|f| f == "COMMUNITY") {
        return None;
    }
    let opt_in = app.backend.notify_prefs().is_some_and(|p| p.is_opt_in_enabled(Some(guild.0)));
    let on = !opt_in != pins::shows_all(guild);
    let e = e.clone();
    Some(MenuItem::check(crate::t!("menu.show_all_channels"), on, move |_, _, cx: &mut App| {
        pins::toggle_show_all(guild);
        e.update(cx, |a, cx| {
            a.rebuild_sidebar();
            cx.notify();
        })
    }))
}
