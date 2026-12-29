use phoenix_backend::types::commands::SlashCommand;
use phoenix_model::Id;
use serde_json::json;

pub const POPULAR: [u64; 2] = [9200, 9201];

const COMMANDS: [(u64, &str, &str); 3] = [
    (9200, "report", "Send a message to the server moderators."),
    (9201, "remind", "Get a reminder in this channel later."),
    (9202, "poll", "Start a quick poll."),
];

pub fn named(bot: Id, id: u64, name: &str) -> Option<SlashCommand> {
    let mut c = list(bot).into_iter().next()?;
    let raw = json!({ "id": id.to_string(), "name": name, "type": 1, "options": [] });
    c.id = id.to_string();
    c.name = name.to_owned();
    c.description = String::new();
    c.raw = raw.clone();
    c.leaf = raw;
    Some(c)
}

pub fn list(bot: Id) -> Vec<SlashCommand> {
    COMMANDS
        .iter()
        .map(|(id, name, desc)| {
            let raw = json!({ "id": id.to_string(), "name": name, "type": 1, "description": desc, "options": [] });
            SlashCommand {
                name: (*name).to_owned(),
                description: (*desc).to_owned(),
                app_name: "Clyde".to_owned(),
                app_description: String::new(),
                app_icon: None,
                raw: raw.clone(),
                id: id.to_string(),
                app_id: Some(bot),
                bot_id: Some(bot),
                kind: 1,
                path: Vec::new(),
                leaf: raw,
                guild_scoped: false,
                nsfw: false,
            }
        })
        .collect()
}

const MESSAGE_COMMANDS: [(u64, &str, u64, &str); 3] = [(9300, "Bookmark it", 9400, "Keeper"), (9301, "Quote it", 9400, "Keeper"), (9302, "Translate", 9401, "Polyglot")];

pub fn message_commands() -> Vec<SlashCommand> {
    MESSAGE_COMMANDS
        .iter()
        .map(|(id, name, app, app_name)| {
            let raw = json!({ "id": id.to_string(), "name": name, "type": 3 });
            SlashCommand {
                name: (*name).to_owned(),
                description: String::new(),
                app_name: (*app_name).to_owned(),
                app_description: String::new(),
                app_icon: None,
                raw: raw.clone(),
                id: id.to_string(),
                app_id: Some(Id(*app)),
                bot_id: None,
                kind: 3,
                path: Vec::new(),
                leaf: raw,
                guild_scoped: false,
                nsfw: false,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn popular_ids_are_listed() {
        let ids: Vec<String> = list(Id(3)).into_iter().map(|c| c.id).collect();
        assert!(POPULAR.iter().all(|p| ids.contains(&p.to_string())));
    }
}
