#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TextCommand {
    React(String),
    Replace { from: String, to: String, all: bool },
}

pub fn parse(text: &str) -> Option<TextCommand> {
    if let Some(name) = quick_react(text) {
        return Some(TextCommand::React(name));
    }
    let (from, rest) = segment(text.strip_prefix("s/")?)?;
    let (to, flags) = segment(rest?)?;
    let flags = flags.unwrap_or_default();
    flags.chars().all(|c| c == 'g').then_some(TextCommand::Replace { from, to, all: !flags.is_empty() })
}

fn quick_react(text: &str) -> Option<String> {
    let t = text.trim();
    let name = t.strip_prefix("+:")?.trim_end_matches(' ').strip_suffix(':')?;
    (!name.is_empty()).then(|| name.to_owned())
}

fn segment(s: &str) -> Option<(String, Option<&str>)> {
    let mut out = String::with_capacity(s.len());
    let mut it = s.char_indices();
    while let Some((i, c)) = it.next() {
        match c {
            '\\' => out.push(it.next()?.1),
            '/' => return Some((out, Some(&s[i + 1..]))),
            _ => out.push(c),
        }
    }
    Some((out, None))
}

pub fn replace(content: &str, from: &str, to: &str, all: bool) -> String {
    if all { content.replace(from, to) } else { content.replacen(from, to, 1) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rep(from: &str, to: &str, all: bool) -> Option<TextCommand> {
        Some(TextCommand::Replace { from: from.into(), to: to.into(), all })
    }

    #[test]
    fn quick_reactions_need_the_whole_shortcode() {
        assert_eq!(parse("+:thumbsup:"), Some(TextCommand::React("thumbsup".into())));
        assert_eq!(parse("+:fire:  "), Some(TextCommand::React("fire".into())));
        assert_eq!(parse("+:fire"), None);
        assert_eq!(parse("+::"), None);
        assert_eq!(parse("hi +:fire:"), None);
    }

    #[test]
    fn search_replace_follows_the_client_syntax() {
        assert_eq!(parse("s/teh/the"), rep("teh", "the", false));
        assert_eq!(parse("s/teh/the/"), rep("teh", "the", false));
        assert_eq!(parse("s/a/b/g"), rep("a", "b", true));
        assert_eq!(parse("s/a\\/b/c"), rep("a/b", "c", false));
        assert_eq!(parse("s/a/b/x"), None);
        assert_eq!(parse("s/a/b/c/d"), None);
        assert_eq!(parse("so/what"), None);
        assert_eq!(parse("s/only"), None);
    }

    #[test]
    fn replace_first_or_all() {
        assert_eq!(replace("aaa", "a", "b", false), "baa");
        assert_eq!(replace("aaa", "a", "b", true), "bbb");
    }
}
