use std::collections::HashSet;
use std::sync::{Mutex, OnceLock};

pub const PREFIX: &str = "@silent";

pub fn split(content: &str) -> Option<&str> {
    let rest = content.strip_prefix(PREFIX)?;
    if !rest.is_empty() && !rest.starts_with(char::is_whitespace) {
        return None;
    }
    Some(rest.trim())
}

fn marked() -> &'static Mutex<HashSet<u64>> {
    static MARKED: OnceLock<Mutex<HashSet<u64>>> = OnceLock::new();
    MARKED.get_or_init(Default::default)
}

pub fn mark(nonce: u64) {
    if let Ok(mut m) = marked().lock() {
        m.insert(nonce);
    }
}

pub fn is_marked(nonce: u64) -> bool {
    marked().lock().is_ok_and(|m| m.contains(&nonce))
}

pub fn forget(nonce: u64) {
    if let Ok(mut m) = marked().lock() {
        m.remove(&nonce);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefix_needs_a_word_boundary() {
        assert_eq!(split("@silent hello there "), Some("hello there"));
        assert_eq!(split("@silent"), Some(""));
        assert_eq!(split("@silent\nline"), Some("line"));
        assert_eq!(split("@silently"), None);
        assert_eq!(split(" @silent hi"), None);
        assert_eq!(split("hi @silent"), None);
    }

    #[test]
    fn marks_are_per_nonce() {
        mark(41);
        assert!(is_marked(41) && !is_marked(42));
        forget(41);
        assert!(!is_marked(41));
    }
}
