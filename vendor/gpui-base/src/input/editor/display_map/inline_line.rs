//! A visual row whose offsets remain in source UTF-8 bytes.
use gpui::{App, Pixels, Point, ShapedLine, SharedString, TextAlign, Window, point, px};
use smallvec::SmallVec;
use std::ops::Range;

pub(crate) struct InlineFragment {
    pub(crate) range: Range<usize>,
    pub(crate) x: Pixels,
    pub(crate) width: Pixels,
    pub(crate) text: Option<ShapedLine>,
}

pub(crate) struct InputLine {
    pub(crate) len: usize,
    pub(crate) width: Pixels,
    pub(crate) text: SharedString,
    content: Content,
}
// Keep the ordinary shaped row inline: boxing it would add an allocation to
// every existing plain-text row. Only token rows allocate fragment storage.
#[allow(clippy::large_enum_variant)]
enum Content {
    Text(ShapedLine),
    Inline(Vec<InlineFragment>),
}
impl From<ShapedLine> for InputLine {
    fn from(line: ShapedLine) -> Self {
        Self {
            len: line.len,
            width: line.width,
            text: line.text.clone(),
            content: Content::Text(line),
        }
    }
}
impl InputLine {
    pub(crate) fn inline(text: SharedString, fragments: Vec<InlineFragment>) -> Self {
        let width = fragments.last().map_or(px(0.), |f| f.x + f.width);
        Self {
            len: text.len(),
            text,
            width,
            content: Content::Inline(fragments),
        }
    }
    pub(crate) fn x_for_index(&self, ix: usize) -> Pixels {
        match &self.content {
            Content::Text(line) => line.x_for_index_in(&line.text, ix),
            Content::Inline(fragments) => {
                for f in fragments {
                    if ix < f.range.end {
                        return f.x
                            + f.text.as_ref().map_or(
                                if ix <= f.range.start { px(0.) } else { f.width },
                                |line| line.x_for_index_in(&line.text, ix.saturating_sub(f.range.start)),
                            );
                    }
                }
                self.width
            }
        }
    }
    pub(crate) fn x_spans(&self, range: Range<usize>) -> SmallVec<[Range<Pixels>; 2]> {
        match &self.content {
            Content::Text(line) => line.x_spans_for_range(&line.text, range),
            Content::Inline(fragments) => {
                let mut spans: SmallVec<[Range<Pixels>; 2]> = SmallVec::new();
                for f in fragments {
                    let start = range.start.max(f.range.start);
                    let end = range.end.min(f.range.end);
                    if start >= end {
                        continue;
                    }
                    let local: SmallVec<[Range<Pixels>; 2]> = match &f.text {
                        Some(line) => line
                            .x_spans_for_range(&line.text, start - f.range.start..end - f.range.start)
                            .into_iter()
                            .map(|span| f.x + span.start..f.x + span.end)
                            .collect(),
                        None => smallvec::smallvec![f.x..f.x + f.width],
                    };
                    for span in local {
                        match spans.last_mut() {
                            Some(last) if (span.start - last.end).abs() < px(0.5) => last.end = span.end,
                            _ => spans.push(span),
                        }
                    }
                }
                spans
            }
        }
    }
    pub(crate) fn visual_step(&self, ix: usize, rightward: bool) -> Option<usize> {
        match &self.content {
            Content::Text(line) => line.visual_caret_step(&line.text, ix, rightward),
            Content::Inline(fragments) => {
                let f = fragments
                    .iter()
                    .find(|f| ix < f.range.end)
                    .or(fragments.last())?;
                let line = f.text.as_ref()?;
                let local = ix.checked_sub(f.range.start)?;
                line.visual_caret_step(&line.text, local, rightward)
                    .map(|step| f.range.start + step)
            }
        }
    }
    pub(crate) fn closest_index_for_x(&self, x: Pixels) -> usize {
        match &self.content {
            Content::Text(line) => line.closest_index_for_x_in(&line.text, x),
            Content::Inline(fragments) => {
                for f in fragments {
                    if x <= f.x + f.width {
                        return f.text.as_ref().map_or(
                            if x - f.x < f.width / 2. {
                                f.range.start
                            } else {
                                f.range.end
                            },
                            |line| f.range.start + line.closest_index_for_x_in(&line.text, x - f.x),
                        );
                    }
                }
                self.len
            }
        }
    }
    pub(crate) fn index_for_x(&self, x: Pixels) -> Option<usize> {
        match &self.content {
            Content::Text(line) => line.index_for_x(x),
            Content::Inline(_) => {
                (x >= px(0.) && x <= self.width).then(|| self.closest_index_for_x(x))
            }
        }
    }
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn paint(
        &self,
        pos: Point<Pixels>,
        height: Pixels,
        align: TextAlign,
        width: Option<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.paint_pass(pos, height, align, width, false, window, cx);
    }
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn paint_background(
        &self,
        pos: Point<Pixels>,
        height: Pixels,
        align: TextAlign,
        width: Option<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.paint_pass(pos, height, align, width, true, window, cx);
    }
    #[allow(clippy::too_many_arguments)]
    fn paint_pass(
        &self,
        pos: Point<Pixels>,
        height: Pixels,
        align: TextAlign,
        width: Option<Pixels>,
        background: bool,
        window: &mut Window,
        cx: &mut App,
    ) {
        let paint = |line: &ShapedLine, pos, align, width, window: &mut Window, cx: &mut App| {
            if background {
                let _ = line.paint_background(pos, height, align, width, window, cx);
            } else {
                let _ = line.paint(pos, height, align, width, window, cx);
            }
        };
        match &self.content {
            Content::Text(line) => paint(line, pos, align, width, window, cx),
            Content::Inline(fragments) => {
                let remaining = (width.unwrap_or(self.width) - self.width).max(px(0.));
                let offset = match align {
                    TextAlign::Right => remaining,
                    TextAlign::Center => remaining / 2.,
                    _ => px(0.),
                };
                for f in fragments {
                    if let Some(line) = &f.text {
                        paint(
                            line,
                            pos + point(offset + f.x, px(0.)),
                            TextAlign::Left,
                            None,
                            window,
                            cx,
                        );
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{FontId, GlyphId, LineLayout, ShapedGlyph, ShapedRun};
    use std::sync::Arc;

    fn line(text: &str, glyphs: &[(f32, usize)], width: f32) -> InputLine {
        let mut shaped = ShapedLine::default();
        *shaped = Arc::new(LineLayout {
            font_size: px(16.),
            width: px(width),
            ascent: px(12.),
            descent: px(4.),
            runs: vec![ShapedRun {
                font_id: FontId(0),
                glyphs: glyphs
                    .iter()
                    .map(|&(x, index)| ShapedGlyph {
                        id: GlyphId(1),
                        position: point(px(x), px(0.)),
                        index,
                        is_emoji: false,
                    })
                    .collect(),
            }],
            len: text.len(),
        });
        shaped.text = SharedString::from(text.to_owned());
        InputLine::from(shaped)
    }

    fn salam() -> InputLine {
        line(
            "\u{0633}\u{0644}\u{0627}\u{0645}",
            &[(0., 6), (10., 4), (20., 2), (30., 0)],
            40.,
        )
    }

    fn spans(line: &InputLine, range: Range<usize>) -> Vec<(f32, f32)> {
        line.x_spans(range)
            .into_iter()
            .map(|span| (f32::from(span.start), f32::from(span.end)))
            .collect()
    }

    #[test]
    fn caret_after_arabic_text_sits_on_its_left_edge() {
        let word = salam();
        assert_eq!(f32::from(word.x_for_index(0)), 40.);
        assert_eq!(f32::from(word.x_for_index(8)), 0.);
        let letter = line("\u{0645}", &[(0., 0)], 10.);
        assert_eq!(f32::from(letter.x_for_index(0)), 10.);
        assert_eq!(f32::from(letter.x_for_index(2)), 0.);
        assert_eq!(letter.closest_index_for_x(px(1.)), 2);
        let latin = line("m", &[(0., 0)], 10.);
        assert_eq!(f32::from(latin.x_for_index(1)), 10.);
    }

    #[test]
    fn selection_of_right_to_left_text_covers_its_glyphs() {
        assert_eq!(spans(&salam(), 2..6), vec![(10., 30.)]);
        assert_eq!(spans(&salam(), 0..8), vec![(0., 40.)]);
        let mixed = line(
            "ab \u{0633}\u{0644} cd",
            &[(0., 0), (10., 1), (20., 2), (30., 5), (40., 3), (50., 7), (60., 8), (70., 9)],
            80.,
        );
        assert_eq!(spans(&mixed, 1..5), vec![(10., 30.), (40., 50.)]);
        assert_eq!(spans(&mixed, 3..7), vec![(30., 50.)]);
        let latin = line("hello", &[(0., 0), (10., 1), (20., 2), (30., 3), (40., 4)], 50.);
        assert_eq!(spans(&latin, 1..3), vec![(10., 30.)]);
    }

    #[test]
    fn arrows_move_along_the_screen_in_right_to_left_text() {
        let word = salam();
        assert_eq!(word.visual_step(0, false), Some(2));
        assert_eq!(word.visual_step(2, false), Some(4));
        assert_eq!(word.visual_step(4, true), Some(2));
        assert_eq!(word.visual_step(8, true), Some(6));
        assert_eq!(word.visual_step(0, true), None);
        assert_eq!(word.visual_step(8, false), None);
        let latin = line("ab", &[(0., 0), (10., 1)], 20.);
        assert_eq!(latin.visual_step(1, false), None);
    }
}
