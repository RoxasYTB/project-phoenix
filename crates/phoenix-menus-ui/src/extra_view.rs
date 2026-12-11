use std::cell::RefCell;

use gpui::{App, ClipboardItem, Context, Entity, SharedString, WeakEntity, Window};
use gpui_component::input::TextareaState;
use phoenix_host::AppHost;
use phoenix_i18n::t;
use phoenix_model::Id;
use phoenix_shop_ui::quests::Quest;
use phoenix_spell as spell;
use phoenix_theme::icons;
use phoenix_ui_kit::context_menu::MenuItem;

use crate::{
    host::MenusHost,
    items::{act, native_link_items},
    links::{SLASH_SUGGEST, SPELLCHECK, quest_link, spellcheck_article_url},
    textarea::{SpellMenu, SpellTarget, TextareaEntry, copy_keys, cut_keys, paste_keys, textarea_layout},
};

pub type Area = Entity<TextareaState>;

pub trait ExtraMenusHost: MenusHost {
    fn composer_area(&self) -> Area;
    fn toggle_local_flag(&mut self, key: &'static str, default: bool, cx: &mut Context<Self>);
    fn set_synced_flag(&mut self, key: &'static str, on: bool, cx: &mut Context<Self>);
    fn pin_search_result(&mut self, channel: Id, msg: Id, pinned: bool, skip: bool, cx: &mut Context<Self>);
    fn mark_unread_at(&mut self, channel: Id, msg: Id, cx: &mut Context<Self>);
    fn delete_at(&mut self, channel: Id, msg: Id, skip: bool, cx: &mut Context<Self>);
    fn hide_quest_bar(&mut self, quest: u64, cx: &mut Context<Self>);
    fn open_quest_why(&mut self, quest: Quest, cx: &mut Context<Self>);
    fn rename_security_key(&mut self, id: String, name: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        crate::extra_state::rename_security_key(id, name, window, cx);
    }
    fn delete_security_key(&mut self, id: String, last: bool, window: &mut Window, cx: &mut Context<Self>) {
        crate::extra_state::delete_security_key(self, id, last, window, cx);
    }
}

thread_local! {
    static TEXTAREA: RefCell<Option<WeakEntity<TextareaState>>> = const { RefCell::new(None) };
}

pub fn set_textarea(area: Option<&Area>) {
    TEXTAREA.with(|t| *t.borrow_mut() = area.map(Entity::downgrade));
}

fn textarea_area<H: ExtraMenusHost>(app: &H) -> Area {
    TEXTAREA.with(|t| t.borrow().as_ref().and_then(|w| w.upgrade())).unwrap_or_else(|| app.composer_area())
}

pub fn spellcheck_on<H: AppHost>(app: &H) -> bool {
    app.local_prefs().flag(SPELLCHECK, true)
}

fn quest_major_items<H: ExtraMenusHost>(e: &Entity<H>, q: &Quest) -> Vec<MenuItem> {
    let quest = q.id;
    let mut items = Vec::new();
    if let Some((label, url)) = q.cta.clone().zip(q.cta_link.clone()) {
        items.push(MenuItem::action(label, Some(icons::path("menu/open-link")), move |_, _, cx: &mut App| cx.open_url(&url)));
    }
    let share = e.clone();
    items.push(MenuItem::action(t!("quests.share"), Some(icons::path("chat/link")), move |_, _, cx: &mut App| {
        cx.write_to_clipboard(ClipboardItem::new_string(quest_link(quest)));
        share.update(cx, |a, cx| a.toast(t!("viewer.link_copied"), cx));
    }));
    items
}

pub fn quest_bar_items<H: ExtraMenusHost>(e: &Entity<H>, q: &Quest) -> Vec<MenuItem> {
    let quest = q.id;
    let mut items = quest_major_items(e, q);
    items.push(MenuItem::Separator);
    items.push(act(e, t!("quests.view_more"), |a, _, cx| a.open_quests_home(cx)).with_icon("quests"));
    items.push(act(e, t!("quests.hide"), move |a, _, cx| a.hide_quest_bar(quest, cx)).with_subtext(t!("quests.hide_hint")));
    items
}

pub fn quest_items<H: ExtraMenusHost>(e: &Entity<H>, q: &Quest) -> Vec<MenuItem> {
    let mut items = quest_major_items(e, q);
    items.push(MenuItem::Separator);
    let why = e.clone();
    let detail = q.clone();
    items.push(MenuItem::action(t!("quests.why"), None, move |_, _, cx: &mut App| {
        let d = detail.clone();
        why.update(cx, |a, cx| a.open_quest_why(d, cx))
    }));
    items
}

fn pref_check<H: ExtraMenusHost>(app: &H, e: &Entity<H>, label: SharedString, key: &'static str, default: bool) -> MenuItem {
    let on = app.local_prefs().flag(key, default);
    let e = e.clone();
    MenuItem::check(label, on, move |_, _, cx: &mut App| e.update(cx, |a, cx| a.toggle_local_flag(key, default, cx)))
}

fn edit_in(area: &Area, label: SharedString, keys: &str, action: fn() -> Box<dyn gpui::Action>) -> MenuItem {
    let area = area.clone();
    MenuItem::action(label, None, move |_, w, cx: &mut App| {
        area.update(cx, |s, cx| s.focus(w, cx));
        w.dispatch_action(action(), cx);
    })
    .with_shortcut(keys)
}

fn synced_check<H: ExtraMenusHost>(app: &H, e: &Entity<H>, label: SharedString, key: &'static str) -> MenuItem {
    let on = app.synced().flag(key);
    let e = e.clone();
    MenuItem::check(label, on, move |_, _, cx: &mut App| e.update(cx, |a, cx| a.set_synced_flag(key, !on, cx)))
}

pub fn spell_target(text: &str, offset: usize, misspelled: impl Fn(&str) -> bool, corrections: impl Fn(&str) -> Option<Vec<String>>, learned: impl Fn(&str) -> Option<String>) -> SpellTarget {
    let word = spell::words::word_at(text, offset).map(|r| (r.clone(), text[r].to_owned())).filter(|(_, w)| misspelled(w));
    let corrections = word.as_ref().and_then(|(_, w)| corrections(w)).unwrap_or_default();
    let learned = if word.is_none() { learned(text) } else { None };
    SpellTarget { word, corrections, learned }
}

fn replace_word(area: &Area, range: std::ops::Range<usize>, word: &str, with: &str, w: &mut Window, cx: &mut App) {
    area.update(cx, |s, cx| {
        let text = s.value().to_string();
        let target = if text.get(range.clone()) == Some(word) { Some(range.clone()) } else { spell::words::nearest(&text, word, s.cursor()) };
        if let Some(r) = target {
            s.set_selected_range(r, cx);
            s.replace(with.to_owned(), w, cx);
        }
        s.focus(w, cx);
    });
}

pub fn textarea_items<H: ExtraMenusHost>(app: &H, e: &Entity<H>, cx: &App) -> Vec<MenuItem> {
    use TextareaEntry as T;
    let spell_on = spellcheck_on(app);
    let area = textarea_area(app);
    let (text, offset, selection) = {
        let st = area.read(cx);
        let sel = st.selected_range();
        (st.value().to_string(), st.context_menu_offset().unwrap_or(st.cursor()), !sel.is_empty())
    };
    let target = if spell_on { spell_target(&text, offset, spell::is_misspelled, spell::suggestions, spell::learned_in) } else { SpellTarget::default() };
    if let Some((_, w)) = &target.word {
        spell::request_suggestions(w, cx);
    }
    let menu = SpellMenu { corrections: target.corrections.len(), misspelled: target.word.is_some(), learned: target.learned.is_some() };
    textarea_layout(true, true, menu, spell_on, selection)
        .into_iter()
        .map(|entry| match entry {
            T::Suggestions => MenuItem::submenu(t!("ta.suggestions"), vec![synced_check(app, e, t!("ta.slash_commands"), SLASH_SUGGEST)]),
            T::SendButton => pref_check(app, e, t!("ta.send_button"), "send-btn", false),
            T::Correction(i) => {
                let with = target.corrections.get(i).cloned().unwrap_or_default();
                let (range, word) = target.word.clone().unwrap_or_default();
                let area = area.clone();
                MenuItem::action(SharedString::from(with.clone()), None, move |_, w, cx: &mut App| replace_word(&area, range.clone(), &word, &with, w, cx))
            }
            T::AddToDictionary => {
                let word = target.word.as_ref().map(|(_, w)| w.clone()).unwrap_or_default();
                MenuItem::action(t!("ta.add_to_dictionary"), None, move |_, w, _| {
                    spell::learn(&word);
                    w.refresh();
                })
            }
            T::RemoveFromDictionary => {
                let word = target.learned.clone().unwrap_or_default();
                MenuItem::action(t!("ta.remove_from_dictionary"), None, move |_, w, _| {
                    spell::unlearn(&word);
                    w.refresh();
                })
            }
            T::Spellcheck => pref_check(app, e, t!("ta.spellcheck"), SPELLCHECK, true),
            T::Languages => MenuItem::action(t!("ta.languages"), None, |_, _, cx: &mut App| cx.open_url(&spellcheck_article_url())),
            T::Cut => edit_in(&area, t!("ta.cut"), cut_keys(), || Box::new(gpui_component::input::Cut)),
            T::Copy => edit_in(&area, t!("ta.copy"), copy_keys(), || Box::new(gpui_component::input::Copy)),
            T::Paste => edit_in(&area, t!("ta.paste"), paste_keys(), || Box::new(gpui_component::input::Paste)),
            T::PastePlain => {
                let area = area.clone();
                MenuItem::action(t!("ta.paste_plain"), None, move |_, w, cx: &mut App| {
                    area.update(cx, |s, cx| s.focus(w, cx));
                    w.dispatch_action(Box::new(gpui_component::input::Paste), cx);
                })
            }
            T::Separator => MenuItem::Separator,
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
pub fn search_result_items<H: ExtraMenusHost>(
    app: &H,
    e: &Entity<H>,
    channel: Id,
    msg: Id,
    author: Id,
    pinned: bool,
    kind: u8,
    link: Option<SharedString>,
) -> Vec<MenuItem> {
    let mut groups: Vec<Vec<MenuItem>> = Vec::new();
    if let Some(sel) = phoenix_chat_ui::selection::selected_text() {
        groups.push(vec![MenuItem::action(t!("ta.copy"), None, |_, _, cx: &mut App| { phoenix_chat_ui::selection::copy(cx); }).with_shortcut(copy_keys())]);
        let url = phoenix_chat_ui::selection::google_url(&sel);
        groups.push(vec![MenuItem::action(t!("msg.search_google"), Some(icons::path("search")), move |_, _, cx: &mut App| cx.open_url(&url))]);
    }
    let rules = phoenix_chat_ui::panels::type_rules(kind);
    let (pin_ok, delete_ok) = (rules.pin, rules.delete);
    let guild = app.channel_guild(channel);
    let manage = app.has_permission(guild, phoenix_backend::perms::MANAGE_MESSAGES);
    let mut acts = Vec::new();
    if pin_ok && (guild.is_none() || app.has_permission(guild, phoenix_backend::perms::MANAGE_MESSAGES | (1 << 51))) {
        let label = if pinned { t!("msg.unpin") } else { t!("msg.pin") };
        let ep = e.clone();
        acts.push(MenuItem::action(label, Some(icons::path("pin")), move |ev, _, cx: &mut App| {
            let skip = ev.modifiers().shift;
            ep.update(cx, |a, cx| a.pin_search_result(channel, msg, pinned, skip, cx))
        }));
    }
    let eu = e.clone();
    acts.push(MenuItem::action(t!("msg.mark_unread"), Some(icons::path("mark-unread")), move |_, _, cx: &mut App| {
        eu.update(cx, |a, cx| a.mark_unread_at(channel, msg, cx))
    }));
    let el = e.clone();
    acts.push(MenuItem::action(t!("msg.copy_link"), Some(icons::path("link")), move |_, _, cx: &mut App| {
        el.update(cx, |a, cx| a.copy_message_link(channel, msg, cx))
    }));
    if delete_ok && (author == app.me().id || manage) {
        let ed = e.clone();
        acts.push(MenuItem::danger(t!("msg.delete"), Some(icons::path("delete")), move |ev, _, cx: &mut App| {
            let skip = ev.modifiers().shift;
            ed.update(cx, |a, cx| a.delete_at(channel, msg, skip, cx))
        }));
    }
    groups.push(acts);
    if let Some(url) = link {
        groups.push(native_link_items(e, url));
    }
    if app.synced().developer_mode {
        groups.push(vec![
            MenuItem::action(t!("msg.copy_id"), Some(icons::path("id")), move |_, _, cx: &mut App| {
                cx.write_to_clipboard(ClipboardItem::new_string(msg.0.to_string()))
            }),
            MenuItem::action(t!("msg.copy_author_id"), Some(icons::path("id")), move |_, _, cx: &mut App| {
                cx.write_to_clipboard(ClipboardItem::new_string(author.0.to_string()))
            }),
        ]);
    }
    let mut out = Vec::new();
    for g in groups {
        if !out.is_empty() {
            out.push(MenuItem::Separator);
        }
        out.extend(g);
    }
    out
}

pub fn security_key_items<H: ExtraMenusHost>(e: &Entity<H>, id: String, name: SharedString, last: bool) -> Vec<MenuItem> {
    let id2 = id.clone();
    let ed = e.clone();
    vec![
        act(e, t!("settings.mfa.key_edit"), move |a, w, cx| a.rename_security_key(id.clone(), name.clone(), w, cx)),
        MenuItem::danger(t!("common.delete"), None, move |_, w, cx: &mut App| {
            let id = id2.clone();
            ed.update(cx, |a, cx| a.delete_security_key(id, last, w, cx))
        }),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spell_target_reads_the_word_under_the_pointer() {
        let text = "salut fauxx ami";
        let t = spell_target(text, 8, |w| w == "fauxx", |_| Some(vec!["faux".into()]), |_| Some("ami".into()));
        assert_eq!(t.word, Some((6..11, "fauxx".to_owned())));
        assert_eq!(t.corrections, vec!["faux".to_owned()]);
        assert_eq!(t.learned, None);
        let t = spell_target(text, 1, |w| w == "fauxx", |_| None, |_| Some("ami".into()));
        assert_eq!(t.word, None);
        assert_eq!(t.learned.as_deref(), Some("ami"));
        let t = spell_target(text, 8, |w| w == "fauxx", |_| None, |_| None);
        assert!(t.corrections.is_empty());
        assert!(spellcheck_article_url().ends_with("/articles/360000877191"));
    }
}
