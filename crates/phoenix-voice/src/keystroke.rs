pub fn split(stroke: &str) -> (&str, &str) {
    match stroke.strip_suffix('-') {
        Some("") => ("", "-"),
        Some(rest) => match rest.strip_suffix('-') {
            Some(mods) => (mods, "-"),
            None => (rest, ""),
        },
        None => stroke.rsplit_once('-').unwrap_or(("", stroke)),
    }
}

pub fn is_modifier(part: &str) -> bool {
    matches!(part, "ctrl" | "alt" | "shift" | "cmd" | "win" | "super" | "platform")
}

#[cfg(test)]
mod tests {
    use super::split;

    #[test]
    fn the_minus_key_is_not_taken_for_a_separator() {
        assert_eq!(split("ctrl-shift-m"), ("ctrl-shift", "m"));
        assert_eq!(split("f8"), ("", "f8"));
        assert_eq!(split("-"), ("", "-"));
        assert_eq!(split("ctrl--"), ("ctrl", "-"));
        assert_eq!(split("ctrl-alt--"), ("ctrl-alt", "-"));
        assert_eq!(split("ctrl-"), ("ctrl", ""));
        assert_eq!(split(""), ("", ""));
    }
}
