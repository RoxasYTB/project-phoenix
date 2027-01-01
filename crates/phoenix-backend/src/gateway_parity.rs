use phoenix_api::gateway::GatewayEvent;
use phoenix_model::Id;
use serde_json::Value;

use crate::types::commands_state::{CallRegion, ModalSpec, ParityEvent, sf};
use crate::types::server_settings::ExprOp;


pub fn from_gateway(ev: &GatewayEvent) -> Option<ParityEvent> {
    let (name, data) = match ev {
        GatewayEvent::Unknown { name, data } => (name, data),
        GatewayEvent::PollVoteAddMany(p) => {
            return Some(ParityEvent::PollVotes {
                channel: Id(p.channel_id.0),
                message: Id(p.message_id.0),
                votes: p.votes.iter().map(|v| (v.answer_id, v.users.iter().map(|u| Id(u.0)).collect())).collect(),
            });
        }
        GatewayEvent::ForumUnreads(f) if !f.permission_denied => return Some(ParityEvent::ForumUnreads { forum: Id(f.channel_id.0) }),
        GatewayEvent::GuildEmojisUpdate(e) => {
            let list = e.emojis.iter().filter_map(|x| serde_json::to_value(x).ok()).collect();
            return Some(ParityEvent::Expr { guild: Id(e.guild_id.0), key: "emojis", op: ExprOp::Replace(list) });
        }
        GatewayEvent::SoundboardSoundUpsert(x) => return Some(ParityEvent::Expr { guild: Id(x.guild_id?.0), key: "sounds", op: ExprOp::Upsert(serde_json::to_value(&**x).ok()?) }),
        GatewayEvent::SoundboardSoundDelete(d) => return Some(ParityEvent::Expr { guild: Id(d.guild_id.0), key: "sounds", op: ExprOp::Remove(d.sound_id.0) }),
        _ => return None,
    };
    match name.as_str() {
        "GUILD_STICKERS_UPDATE" => Some(ParityEvent::Expr { guild: sf(data.get("guild_id"))?, key: "stickers", op: ExprOp::Replace(data.get("stickers")?.as_array()?.clone()) }),
        "GUILD_BAN_ADD" | "GUILD_BAN_REMOVE" => Some(ParityEvent::Ban {
            guild: sf(data.get("guild_id"))?,
            user: data.get("user").filter(|u| u.is_object())?.clone(),
            add: name == "GUILD_BAN_ADD",
        }),
        "INTERACTION_MODAL_CREATE" => ModalSpec::from_value(data).map(ParityEvent::Modal),
        "INTERACTION_CREATE" => Some(ParityEvent::InteractionCreate { nonce: sf(data.get("nonce"))?.0, id: sf(data.get("id"))? }),
        "INTERACTION_SUCCESS" => Some(ParityEvent::InteractionSuccess { nonce: sf(data.get("nonce"))?.0, id: sf(data.get("id"))? }),
        "INTERACTION_FAILURE" => Some(ParityEvent::InteractionFailed { nonce: sf(data.get("nonce")).map(|n| n.0) }),
        "APPLICATION_COMMAND_AUTOCOMPLETE_RESPONSE" => Some(ParityEvent::Autocomplete {
            nonce: sf(data.get("nonce"))?.0,
            choices: data
                .get("choices")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .map(|c| (crate::slash::choice_name(c).to_owned(), c.get("value").cloned().unwrap_or(Value::Null)))
                        .collect()
                })
                .unwrap_or_default(),
        }),
        "CALL_CREATE" | "CALL_UPDATE" | "CALL_DELETE" => Some(ParityEvent::Call {
            channel: sf(data.get("channel_id"))?,
            message: if name == "CALL_DELETE" { None } else { sf(data.get("message_id")) },
            ringing: if name == "CALL_DELETE" {
                Vec::new()
            } else {
                match data.get("ringing").and_then(Value::as_array) {
                    Some(a) => a.iter().filter_map(|v| sf(Some(v))).collect(),
                    None => data.get("ongoing_rings").and_then(Value::as_object).map(|o| o.keys().filter_map(|k| k.parse().ok().map(Id)).collect()).unwrap_or_default(),
                }
            },
            voice: if name == "CALL_DELETE" {
                Some(Vec::new())
            } else {
                data.get("voice_states").and_then(Value::as_array).map(|a| a.iter().filter_map(|v| sf(v.get("user_id"))).collect())
            },
            region: (name != "CALL_DELETE").then(|| CallRegion {
                id: data.get("region").and_then(Value::as_str).map(str::to_owned),
                updated: name == "CALL_UPDATE",
            }),
        }),
        "MESSAGE_POLL_VOTE_ADD" | "MESSAGE_POLL_VOTE_REMOVE" => Some(ParityEvent::PollVote {
            channel: sf(data.get("channel_id"))?,
            message: sf(data.get("message_id"))?,
            user: sf(data.get("user_id"))?,
            answer: data.get("answer_id").and_then(Value::as_u64)? as u32,
            add: name.ends_with("ADD"),
        }),
        "RECENT_MENTION_DELETE" => Some(ParityEvent::RecentMentionDelete(sf(data.get("message_id"))?)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn calls_carry_their_voice_states() {
        let ev = |name: &str, data: Value| from_gateway(&GatewayEvent::Unknown { name: name.into(), data });
        let create = ev("CALL_CREATE", json!({"channel_id":"4","message_id":"12","ringing":["9"],"voice_states":[{"user_id":"1","channel_id":"4"}]}));
        assert!(matches!(create, Some(ParityEvent::Call { channel: Id(4), message: Some(Id(12)), ref ringing, voice: Some(ref v), .. }) if ringing == &[Id(9)] && v == &[Id(1)]));
        let update = ev("CALL_UPDATE", json!({"channel_id":"4","ringing":[]}));
        assert!(matches!(update, Some(ParityEvent::Call { voice: None, .. })));
        let rings = ev("CALL_UPDATE", json!({"channel_id":"4","ongoing_rings":{"9":{"ringer_id":"1"}}}));
        assert!(matches!(rings, Some(ParityEvent::Call { ref ringing, .. }) if ringing == &[Id(9)]));
        let delete = ev("CALL_DELETE", json!({"channel_id":"4"}));
        assert!(matches!(delete, Some(ParityEvent::Call { voice: Some(ref v), region: None, .. }) if v.is_empty()));
        let moved = ev("CALL_UPDATE", json!({"channel_id":"4","region":"rotterdam"}));
        assert!(matches!(moved, Some(ParityEvent::Call { region: Some(CallRegion { ref id, updated: true }), .. }) if id.as_deref() == Some("rotterdam")));
    }

    #[test]
    fn recent_mention_delete_names_the_message() {
        let ev = from_gateway(&GatewayEvent::Unknown {
            name: "RECENT_MENTION_DELETE".into(),
            data: json!({"message_id":"1446201930290413588"}),
        });
        assert!(matches!(ev, Some(ParityEvent::RecentMentionDelete(Id(1446201930290413588)))));
    }

    #[test]
    fn modal_both_layouts() {
        let v = json!({"id":"7","custom_id":"form","title":"Report","application":{"id":"9","name":"Bot"},
            "channel_id":"3",
            "components":[
                {"type":1,"components":[{"type":4,"custom_id":"a","label":"Name","style":1}]},
                {"type":18,"label":"Why","description":"Tell us","component":{"type":4,"custom_id":"b","style":2,"required":false,"max_length":400}}
            ]});
        let m = ModalSpec::from_value(&v).unwrap();
        assert_eq!((m.id, m.app, m.channel), (Id(7), Id(9), Some(Id(3))));
        assert_eq!(m.inputs.len(), 2);
        assert_eq!(m.inputs[0].label, "Name");
        assert_eq!(m.inputs[1].label, "Why");
        assert_eq!(m.inputs[1].style, 2);
        assert!(!m.inputs[1].required);
        assert_eq!(m.inputs[1].max, Some(400));
    }

    #[test]
    fn gateway_poll_votes_and_bans() {
        let raw = r#"{"channel_id":"1","message_id":"2","votes":[{"answer_id":3,"users":["4","5"]}]}"#;
        let ev = phoenix_api::gateway::parse_dispatch("MESSAGE_POLL_VOTE_ADD_MANY", raw);
        let Some(ParityEvent::PollVotes { channel, message, votes }) = from_gateway(&ev) else { panic!("votes") };
        assert_eq!((channel, message, votes), (Id(1), Id(2), vec![(3, vec![Id(4), Id(5)])]));
        let ban = GatewayEvent::Unknown { name: "GUILD_BAN_REMOVE".into(), data: json!({"guild_id":"9","user":{"id":"7","username":"a"}}) };
        assert!(matches!(from_gateway(&ban), Some(ParityEvent::Ban { guild: Id(9), add: false, .. })));
        let st = GatewayEvent::Unknown { name: "GUILD_STICKERS_UPDATE".into(), data: json!({"guild_id":"9","stickers":[{"id":"3"}]}) };
        assert!(matches!(from_gateway(&st), Some(ParityEvent::Expr { guild: Id(9), key: "stickers", op: ExprOp::Replace(l) }) if l.len() == 1));
        let em = phoenix_api::gateway::parse_dispatch("GUILD_EMOJIS_UPDATE", r#"{"guild_id":"9","emojis":[{"id":"4","name":"x"}]}"#);
        let Some(ParityEvent::Expr { key: "emojis", op: ExprOp::Replace(l), .. }) = from_gateway(&em) else { panic!("emojis") };
        assert_eq!((l[0]["id"].as_str(), l[0]["name"].as_str()), (Some("4"), Some("x")));
        let del = phoenix_api::gateway::parse_dispatch("GUILD_SOUNDBOARD_SOUND_DELETE", r#"{"guild_id":"9","sound_id":"42"}"#);
        assert!(matches!(from_gateway(&del), Some(ParityEvent::Expr { key: "sounds", op: ExprOp::Remove(42), .. })));
    }

    #[test]
    fn gateway_poll_vote() {
        let ev = GatewayEvent::Unknown {
            name: "MESSAGE_POLL_VOTE_REMOVE".into(),
            data: json!({"channel_id":"1","message_id":"2","user_id":"3","answer_id":4}),
        };
        assert!(matches!(
            from_gateway(&ev),
            Some(ParityEvent::PollVote { message: Id(2), answer: 4, add: false, .. })
        ));
    }
}
