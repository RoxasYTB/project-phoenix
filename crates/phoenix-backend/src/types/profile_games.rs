use gpui::SharedString;
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Favorite,
    Current,
    WantToPlay,
    Played,
}

impl Kind {
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "favorite_games" => Self::Favorite,
            "current_games" => Self::Current,
            "want_to_play_games" => Self::WantToPlay,
            "played_games" => Self::Played,
            _ => return None,
        })
    }
    pub fn cap(self) -> usize {
        match self {
            Self::Favorite => 1,
            Self::Current => 5,
            _ => 20,
        }
    }
}

pub const EXCLUDED: [u64; 77] = [
    484425151631589378, 1124351896166076496, 1124351975702679583, 1124353289857810612, 1124353460880556183, 1124353599590379552, 1124354036020297778, 1124354174310699169,
    1124354219374297238, 1124354724301393940, 1124355292591829002, 1124355334593593364, 1124355447323906128, 1124355979383943238, 1124356108509786252, 1124356199043846164,
    1124357045823488140, 1124357133526384761, 1124357256008450188, 1124357277042888804, 1124357563014725652, 1124357621219086427, 1124357688621551638, 1124358061314818138,
    1124358311232426086, 1124358369315139704, 1124358585397293186, 1124358634739093554, 1124358645010935888, 1124358853446873148, 1124359047932555324, 1124359276488573050,
    1124359293873963008, 1124359312932884551, 1124359434689335407, 1124359758556708915, 1124360177634791564, 1124360363962552450, 1124360393519804557, 1124360545580093551,
    1124360662131425361, 1124360678858309652, 1129504691517136927, 1129504937424986152, 1129505486010589265, 1130001171172561006, 1131042996108927056, 1132690430694264872,
    1138683327470108773, 1185733153193725952, 1201723489271431208, 1202901407431266324, 1216022702519746742, 1222062501890625598, 1251038428578189345, 1262015762298830888,
    1264748775877120030, 1294962893057429605, 1297635514555306004, 1328800843922804786, 1340125468736618546, 1345440503465906216, 1366277825207861270, 1370943538572824626,
    1373812493151113266, 1381135699486445642, 1384291534962430072, 1428188279433597048, 1429242833394729142, 1441988763529117706, 1445221962757701702, 1445976787174686730,
    1447467809293733930, 1447664345839571158, 1455772568979116103, 1458671686131122269, 1459562537145077832,
];

pub fn excluded(id: u64) -> bool {
    EXCLUDED.contains(&id)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Game {
    pub id: u64,
    pub name: SharedString,
    pub cover: Option<SharedString>,
    pub icon: Option<SharedString>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GameWidget {
    pub kind: Kind,
    pub games: Vec<Game>,
    pub order: usize,
}

pub fn widget_ids(widgets: &[Value]) -> Vec<(usize, Kind, Vec<u64>)> {
    widgets
        .iter()
        .enumerate()
        .filter_map(|(order, w)| {
            let d = w.get("data")?;
            let kind = Kind::parse(d.get("type")?.as_str()?)?;
            let ids = d
                .get("games")?
                .as_array()?
                .iter()
                .filter_map(|g| g.get("game_id")?.as_str()?.parse().ok())
                .take(kind.cap())
                .collect();
            Some((order, kind, ids))
        })
        .collect()
}

pub fn parse_game(id: u64, v: &Value) -> Game {
    let cover = v
        .get("media")
        .and_then(|m| m.get("cover_url").or_else(|| m.get("cover").and_then(|c| c.get("value"))))
        .and_then(Value::as_str)
        .filter(|u| !u.is_empty())
        .map(|u| if u.starts_with("//") { format!("https:{u}") } else { u.to_owned() })
        .map(Into::into);
    let name = v.get("name").and_then(Value::as_str).unwrap_or_default().to_owned();
    let icon = v
        .get("icon_hash")
        .and_then(Value::as_str)
        .filter(|h| !h.is_empty())
        .map(|h| format!("https://cdn.discordapp.com/app-icons/{id}/{h}.png?size=48").into());
    Game { id, name: name.into(), cover, icon }
}
