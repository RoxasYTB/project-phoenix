use phoenix_backend::types::commands::SlashCommand;
use phoenix_model::Id;
use serde_json::json;

pub const POPULAR: [u64; 2] = [9200, 9201];

const COMMANDS: [(u64, &str, &str); 3] = [
    (9200, "report", "Send a message to the server moderators."),
    (9201, "remind", "Get a reminder in this channel later."),
    (9202, "poll", "Start a quick poll."),
];

pub fn list(bot: Id) -> Vec<SlashCommand> {
    COMMANDS
        .iter()
        .map(|(id, name, desc)| {
            let raw = json!({ "id": id.to_string(), "name": name, "type": 1, "description": desc, "options": [] });
            SlashCommand {
                name: (*name).to_owned(),
                description: (*desc).to_owned(),
                app_name: "Clyde".to_owned(),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn popular_ids_are_listed() {
        let ids: Vec<String> = list(Id(3)).into_iter().map(|c| c.id).collect();
        assert!(POPULAR.iter().all(|p| ids.contains(&p.to_string())));
    }
}
