use std::ops::Range;

use gpui::{AnyElement, App, ClickEvent, FontWeight, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div, prelude::*};
use phoenix_theme::{Palette, c, ca, fz, generated::idx, z};

use crate::tk;

type Callback = Box<dyn Fn(&mut Window, &mut App)>;

#[derive(Debug, PartialEq, Eq)]
enum PreviewPart {
    Text(Range<usize>),
    Emoji { range: Range<usize>, in_mention: bool },
}

fn preview_parts(text: &str, mentions: &[Range<usize>]) -> Vec<PreviewPart> {
    let tokens = phoenix_text::richtext::emoji_ranges(text);
    if tokens.is_empty() {
        return Vec::new();
    }
    let mut parts = Vec::new();
    let mut at = 0;
    for (r, _) in tokens {
        if r.start > at {
            parts.push(PreviewPart::Text(at..r.start));
        }
        let in_mention = mentions.iter().any(|m| m.start <= r.start && r.end <= m.end);
        parts.push(PreviewPart::Emoji { range: r.clone(), in_mention });
        at = r.end;
    }
    if at < text.len() {
        parts.push(PreviewPart::Text(at..text.len()));
    }
    parts
}

pub fn preview_text(d: gpui::Stateful<gpui::Div>, text: SharedString, mentions: &[Range<usize>]) -> gpui::Stateful<gpui::Div> {
    let seg = |a: usize, b: usize| -> AnyElement {
        let hl: Vec<_> = mentions
            .iter()
            .filter(|r| r.start < b && r.end > a)
            .map(|r| {
                (
                    r.start.max(a) - a..r.end.min(b) - a,
                    gpui::HighlightStyle { color: Some(c(Palette::MENTION_FG)), background_color: Some(ca(Palette::MENTION_BG)), font_weight: Some(FontWeight::MEDIUM), ..Default::default() },
                )
            })
            .collect();
        let t = SharedString::from(text[a..b].to_string());
        if hl.is_empty() { t.into_any_element() } else { gpui::StyledText::new(t).with_highlights(hl).into_any_element() }
    };
    let parts = preview_parts(&text, mentions);
    if parts.is_empty() {
        return d.child(seg(0, text.len()));
    }
    let mut row = d.flex().items_center();
    for part in parts {
        match part {
            PreviewPart::Text(r) => {
                row = row.child(div().flex_none().child(seg(r.start, r.end)));
            }
            PreviewPart::Emoji { range, in_mention } => {
                row = row.child(
                    div()
                        .flex_none()
                        .size(z(18.))
                        .when(in_mention, |e| e.bg(ca(Palette::MENTION_BG)))
                        .child(phoenix_media::emoji::emoji_element(&text[range], 18. * phoenix_theme::zoom())),
                );
            }
        }
    }
    row
}

#[derive(IntoElement)]
pub struct ReplyLine {
    pub msg: u64,
    pub compact: bool,
    pub avatar: Option<AnyElement>,
    pub bot_tag: Option<AnyElement>,
    pub author: AnyElement,
    pub server_tag: Option<AnyElement>,
    pub text: SharedString,
    pub mentions: Vec<Range<usize>>,
    pub italic: bool,
    pub trailing: Option<AnyElement>,
    pub edited: Option<AnyElement>,
    pub on_jump: Callback,
}

impl RenderOnce for ReplyLine {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let compact = self.compact;
        let on_jump = self.on_jump;
        div()
            .relative()
            .h(fz(if compact { 20. } else { 18. }))
            .when(!compact, |d| d.mb(z(4.)))
            .when(compact, |d| d.ml(z(-24.)).pl(z(10.)))
            .flex()
            .items_center()
            .gap(z(4.))
            .text_size(fz(14.))
            .line_height(fz(18.))
            .text_color(tk(idx::TEXT_DEFAULT))
            .child(
                div()
                    .absolute()
                    .left(z(if compact { -23. } else { -41. }))
                    .top(z(9.))
                    .w(z(if compact { 29. } else { 37. }))
                    .h(z(if compact { 11. } else { 13. }))
                    .border_l_2()
                    .border_t_2()
                    .rounded_tl(z(6.))
                    .border_color(tk(idx::SPINE_DEFAULT))
                    .hover(|s| s.border_color(tk(idx::INTERACTIVE_TEXT_DEFAULT))),
            )
            .children(self.avatar)
            .children(self.bot_tag)
            .child(self.author)
            .children(self.server_tag)
            .child(preview_text(
                div()
                    .flex_initial()
                    .min_w_0()
                    .text_color(tk(idx::TEXT_DEFAULT))
                    .hover(|s| s.text_color(tk(idx::TEXT_STRONG)))
                    .id(("reply-jump", self.msg))
                    .cursor_pointer()
                    .on_click(move |_: &ClickEvent, w, cx| on_jump(w, cx))
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis()
                    .when(self.italic, |d| d.italic().pr(z(2.))),
                self.text,
                &self.mentions,
            ))
            .children(self.trailing)
            .children(self.edited)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_splits_unicode_and_custom_emoji_with_mentions() {
        assert!(preview_parts("plain reply", &[]).is_empty());

        let text = "no reply 😢 <:pepe:42> @User🔥";
        let mention_start = text.find("@User🔥").unwrap();
        let mention = mention_start..text.len();
        let cry = text.find('😢').unwrap()..text.find('😢').unwrap() + '😢'.len_utf8();
        let custom = text.find("<:pepe:42>").unwrap()..text.find("<:pepe:42>").unwrap() + "<:pepe:42>".len();
        let fire = text.find('🔥').unwrap()..text.find('🔥').unwrap() + '🔥'.len_utf8();

        assert_eq!(
            preview_parts(text, std::slice::from_ref(&mention)),
            vec![
                PreviewPart::Text(0..cry.start),
                PreviewPart::Emoji { range: cry.clone(), in_mention: false },
                PreviewPart::Text(cry.end..custom.start),
                PreviewPart::Emoji { range: custom.clone(), in_mention: false },
                PreviewPart::Text(custom.end..fire.start),
                PreviewPart::Emoji { range: fire, in_mention: true },
            ]
        );
    }
}
