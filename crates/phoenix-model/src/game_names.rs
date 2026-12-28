use std::collections::HashMap;
use std::sync::{LazyLock, RwLock};

static NAMES: LazyLock<RwLock<HashMap<u64, String>>> = LazyLock::new(Default::default);

pub fn remember(id: u64, name: &str) {
    if name.is_empty() {
        return;
    }
    if let Ok(mut m) = NAMES.write()
        && m.get(&id).is_none_or(|n| n != name)
    {
        m.insert(id, name.to_owned());
    }
}

pub fn get(id: u64) -> Option<String> {
    NAMES.read().ok().and_then(|m| m.get(&id).cloned())
}

#[cfg(test)]
mod tests {
    #[test]
    fn remembers_the_last_name_and_ignores_empty_ones() {
        super::remember(77, "Palworld");
        super::remember(77, "");
        assert_eq!(super::get(77).as_deref(), Some("Palworld"));
        assert_eq!(super::get(78), None);
    }
}
