use std::collections::HashMap;
use std::sync::Arc;

use gpui::{App, SharedString};

#[derive(Clone, Debug, PartialEq)]
pub struct Cue {
    pub start: f64,
    pub end: f64,
    pub text: SharedString,
}

fn timestamp(s: &str) -> Option<f64> {
    let parts: Vec<&str> = s.trim().split(':').collect();
    if !(2..=3).contains(&parts.len()) {
        return None;
    }
    parts.iter().try_fold(0., |total, p| {
        p.replace(',', ".").parse::<f64>().ok().filter(|v| v.is_finite() && *v >= 0.).map(|v| total * 60. + v)
    })
}

fn plain(line: &str) -> String {
    let mut out = String::new();
    let mut tag = false;
    for c in line.chars() {
        match c {
            '<' => tag = true,
            '>' if tag => tag = false,
            _ if !tag => out.push(c),
            _ => {}
        }
    }
    out.replace("&lt;", "<").replace("&gt;", ">").replace("&nbsp;", " ").replace("&amp;", "&")
}

pub fn parse_vtt(source: &str) -> Vec<Cue> {
    let source = source.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    if !source.starts_with("WEBVTT") {
        return Vec::new();
    }
    source
        .split("\n\n")
        .filter_map(|block| {
            let mut lines = block.lines().skip_while(|l| !l.contains("-->"));
            let (start, rest) = lines.next()?.split_once("-->")?;
            let start = timestamp(start)?;
            let end = timestamp(rest.split_whitespace().next()?)?;
            let text = lines.map(plain).collect::<Vec<_>>().join("\n");
            (!text.trim().is_empty()).then(|| Cue { start, end, text: text.into() })
        })
        .collect()
}

pub fn cue_at(cues: &[Cue], secs: f64) -> Option<&Cue> {
    cues.iter().find(|c| secs >= c.start && secs < c.end)
}

struct Track {
    cues: Arc<[Cue]>,
    shown: bool,
}

#[derive(Default)]
struct Tracks(HashMap<SharedString, Track>);

impl gpui::Global for Tracks {}

pub fn set(cx: &mut App, key: &SharedString, cues: Vec<Cue>) {
    let tracks = &mut cx.default_global::<Tracks>().0;
    if cues.is_empty() {
        tracks.remove(key);
    } else {
        tracks.insert(key.clone(), Track { cues: cues.into(), shown: true });
    }
}

pub fn shown(cx: &App, key: &SharedString) -> Option<bool> {
    cx.try_global::<Tracks>()?.0.get(key).map(|t| t.shown)
}

pub fn toggle(cx: &mut App, key: &SharedString) {
    if let Some(t) = cx.default_global::<Tracks>().0.get_mut(key) {
        t.shown = !t.shown;
    }
}

pub fn text_at(cx: &App, key: &SharedString, secs: f64) -> Option<SharedString> {
    let track = cx.try_global::<Tracks>()?.0.get(key).filter(|t| t.shown)?;
    cue_at(&track.cues, secs).map(|c| c.text.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "\u{feff}WEBVTT\r\n\r\nNOTE intro\r\n\r\n1\r\n00:00.500 --> 00:02.000 line:90%\r\n<i>Salut</i> &amp; bienvenue\r\nà tous\r\n\r\n00:01:00.000 --> 00:01:01,500\r\nSuite\r\n\r\nbad --> 00:03.000\r\nperdu\r\n";

    #[test]
    fn webvtt_cues_are_read_without_tags() {
        let cues = parse_vtt(SAMPLE);
        assert_eq!(cues.len(), 2);
        assert_eq!((cues[0].start, cues[0].end, cues[0].text.as_ref()), (0.5, 2., "Salut & bienvenue\nà tous"));
        assert_eq!((cues[1].start, cues[1].end), (60., 61.5));
        assert!(parse_vtt("<html>404</html>").is_empty());
    }

    #[test]
    fn the_cue_follows_the_playback_position() {
        let cues = parse_vtt(SAMPLE);
        assert_eq!(cue_at(&cues, 0.4), None);
        assert_eq!(cue_at(&cues, 0.5).map(|c| c.start), Some(0.5));
        assert_eq!(cue_at(&cues, 2.), None);
        assert_eq!(cue_at(&cues, 61.).map(|c| c.text.as_ref()), Some("Suite"));
    }
}
