use std::{cell::RefCell, collections::HashMap, rc::Rc, sync::OnceLock};

use phoenix_model::Id;
use phoenix_text::richtext::RenderedMessage;

struct Entry {
    message: Rc<RenderedMessage>,
    used: u64,
}

#[derive(Default)]
struct Cache {
    style: u32,
    tick: u64,
    items: HashMap<(u64, u64), Entry>,
}

thread_local! {
    static CACHE: RefCell<Cache> = RefCell::new(Cache::default());
}

fn capacity() -> usize {
    static CAP: OnceLock<usize> = OnceLock::new();
    *CAP.get_or_init(|| {
        std::env::var("PHX_RENDERED_ROWS")
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(512)
            .max(16)
    })
}

pub fn get_or(ch: Id, msg: Id, render: impl FnOnce() -> RenderedMessage) -> Rc<RenderedMessage> {
    let style = phoenix_theme::style_generation();
    CACHE.with_borrow_mut(|c| {
        if c.style != style {
            c.style = style;
            c.items.clear();
        }
        c.tick += 1;
        let tick = c.tick;
        let key = (ch.0, msg.0);
        if let Some(e) = c.items.get_mut(&key) {
            e.used = tick;
            return e.message.clone();
        }
        let message = Rc::new(render());
        let cap = capacity();
        if c.items.len() >= cap
            && let Some(old) = c.items.iter().min_by_key(|(_, e)| e.used).map(|(k, _)| *k)
        {
            c.items.remove(&old);
        }
        c.items.insert(key, Entry { message: message.clone(), used: tick });
        message
    })
}

pub fn invalidate(ch: Id, msg: Id) {
    CACHE.with_borrow_mut(|c| {
        c.items.remove(&(ch.0, msg.0));
    });
}

pub fn invalidate_channel(ch: Id) {
    CACHE.with_borrow_mut(|c| {
        c.items.retain(|(key, _), _| *key != ch.0);
    });
}

pub fn clear() {
    CACHE.with_borrow_mut(|c| c.items.clear());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(preview: &str) -> RenderedMessage {
        RenderedMessage { preview: preview.into(), ..Default::default() }
    }

    #[test]
    fn a_rendered_row_is_reused_until_it_is_invalidated() {
        clear();
        let first = get_or(Id(1), Id(2), || message("first"));
        let second = get_or(Id(1), Id(2), || panic!("rendered twice"));
        assert!(Rc::ptr_eq(&first, &second));
        invalidate(Id(1), Id(2));
        let third = get_or(Id(1), Id(2), || message("third"));
        assert_eq!(third.preview.as_ref(), "third");
    }

    #[test]
    fn dropping_a_channel_drops_its_rows() {
        clear();
        let _ = get_or(Id(1), Id(2), || message("one"));
        let _ = get_or(Id(3), Id(4), || message("two"));
        invalidate_channel(Id(1));
        let three = get_or(Id(3), Id(4), || panic!("rendered twice"));
        assert_eq!(three.preview.as_ref(), "two");
        let one = get_or(Id(1), Id(2), || message("again"));
        assert_eq!(one.preview.as_ref(), "again");
    }
}
