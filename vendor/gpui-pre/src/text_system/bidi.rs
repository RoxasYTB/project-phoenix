// PHOENIX PATCH (bidi, docs/gpui-patches.md): shared helpers for right-to-left runs and
// visual hit testing. Platform shapers hand runs over in visual order (x ascending), and the
// glyph indices of a right-to-left run then go down. These helpers keep the caret, hit
// testing and selection boxes right on such lines.

use super::LineWrapper;
use super::DecorationRun;
use crate::{LineLayout, Pixels, WrapBoundary, WrappedLineLayout, px};
use smallvec::SmallVec;
use std::ops::Range;

/// Whether `c` belongs to a right-to-left script block (Hebrew, Arabic, Syriac, Thaana, N'Ko,
/// Samaritan, Mandaic and their presentation forms).
pub fn is_right_to_left_char(c: char) -> bool {
    matches!(
        c as u32,
        0x0590..=0x08FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF | 0x10800..=0x10FFF | 0x1E800..=0x1EFFF
    )
}

/// Whether `text` has a character from a right-to-left script.
pub fn has_right_to_left_text(text: &str) -> bool {
    text.chars().any(is_right_to_left_char)
}

/// Whether the first strong character of `text` is right-to-left, the paragraph direction rule
/// of UAX #9 (P2, P3).
pub fn starts_right_to_left(text: &str) -> bool {
    text.chars()
        .find(|&c| is_right_to_left_char(c) || c.is_alphabetic())
        .is_some_and(is_right_to_left_char)
}

/// Left edge of every glyph of a shaped run, from `(advance, offset)` pairs in the order the
/// shaper returned the glyphs.
///
/// A left-to-right run starts at `origin_x` and moves right. A right-to-left run (odd bidi
/// level, as DirectWrite reports it) starts at its right edge `origin_x` and moves left, with
/// glyphs and advances still in logical order; a positive `offset` moves a glyph along the
/// reading direction.
pub fn glyph_run_positions(
    origin_x: f32,
    right_to_left: bool,
    glyphs: impl IntoIterator<Item = (f32, f32)>,
) -> impl Iterator<Item = f32> {
    glyphs
        .into_iter()
        .scan(origin_x, move |pen, (advance, offset)| {
            if right_to_left {
                *pen -= advance;
                Some(*pen - offset)
            } else {
                let x = *pen + offset;
                *pen += advance;
                Some(x)
            }
        })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct VisualCluster {
    pub left: Pixels,
    pub right: Pixels,
    pub start: usize,
    pub end: usize,
    pub right_to_left: bool,
    pub run_ix: usize,
}

impl VisualCluster {
    fn leading_x(&self) -> Pixels {
        if self.right_to_left { self.right } else { self.left }
    }

    fn trailing_x(&self) -> Pixels {
        if self.right_to_left { self.left } else { self.right }
    }
}

/// A piece of one decoration run on one row of a line, from the left edge of its leftmost
/// cluster to the right edge of its rightmost one, in unwrapped layout coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct DecorationSpan {
    pub row: usize,
    pub left: Pixels,
    pub right: Pixels,
    pub run: usize,
}

/// End offsets of the decoration runs, for [`decoration_run_at`].
pub(crate) fn decoration_run_ends(runs: &[DecorationRun]) -> SmallVec<[usize; 16]> {
    runs.iter()
        .scan(0, |end, run| {
            *end += run.len as usize;
            Some(*end)
        })
        .collect()
}

/// The decoration run that styles the byte at `index`.
pub(crate) fn decoration_run_at(ends: &[usize], index: usize) -> Option<usize> {
    let run = ends.partition_point(|&end| end <= index);
    (run < ends.len()).then_some(run)
}

impl LineLayout {
    /// Whether glyph indices and x positions both grow along the runs, i.e. the line has no
    /// right-to-left run. Hit testing takes the plain left-to-right path then. Shapers may
    /// store a right-to-left run in visual order (indices going down) or in logical order
    /// (x going down); either one takes the bidi path.
    pub fn is_logically_ordered(&self) -> bool {
        let mut last_index = 0;
        let mut last_x = f32::MIN;
        for run in &self.runs {
            for glyph in &run.glyphs {
                if glyph.index < last_index || glyph.position.x.0 < last_x {
                    return false;
                }
                last_index = glyph.index;
                last_x = glyph.position.x.0;
            }
        }
        true
    }

    pub(crate) fn visual_clusters(&self) -> SmallVec<[VisualCluster; 32]> {
        self.visual_clusters_in(None)
    }

    fn visual_clusters_in(&self, text: Option<&str>) -> SmallVec<[VisualCluster; 32]> {
        let mut glyphs: SmallVec<[(Pixels, usize, usize); 64]> = self
            .runs
            .iter()
            .enumerate()
            .flat_map(|(run_ix, run)| {
                run.glyphs
                    .iter()
                    .map(move |glyph| (glyph.position.x, glyph.index, run_ix))
            })
            .collect();
        if !glyphs.is_sorted_by(|a, b| a.0 <= b.0) {
            glyphs.sort_by(|a, b| a.0.cmp(&b.0));
        }

        let mut clusters: SmallVec<[VisualCluster; 32]> = SmallVec::new();
        for (x, index, run_ix) in glyphs {
            if let Some(last) = clusters.last_mut()
                && last.start == index
            {
                continue;
            }
            if let Some(last) = clusters.last_mut() {
                last.right = x.max(last.left);
            }
            clusters.push(VisualCluster {
                left: x,
                right: x,
                start: index,
                end: index,
                right_to_left: false,
                run_ix,
            });
        }
        if let Some(last) = clusters.last_mut() {
            last.right = self.width.max(last.left);
        }

        let mut starts: SmallVec<[usize; 32]> = clusters.iter().map(|c| c.start).collect();
        starts.sort_unstable();
        starts.dedup();
        for cluster in &mut clusters {
            let next = starts.partition_point(|&s| s <= cluster.start);
            cluster.end = starts.get(next).copied().unwrap_or(self.len).max(cluster.start);
        }
        let count = clusters.len();
        for ix in 0..count {
            let VisualCluster { start, end, .. } = clusters[ix];
            let precedes_next = ix + 1 < count && clusters[ix + 1].end == start;
            let follows_previous = ix > 0 && clusters[ix - 1].start == end && end > start;
            let left_to_right = (ix > 0 && clusters[ix - 1].end == start)
                || (ix + 1 < count && clusters[ix + 1].start == end && end > start);
            clusters[ix].right_to_left = if precedes_next || follows_previous || left_to_right {
                precedes_next || follows_previous
            } else {
                text.and_then(|text| text.get(start..)?.chars().next())
                    .is_some_and(is_right_to_left_char)
            };
        }
        clusters
    }

    /// The visual pieces of every decoration run, row by row. On a line with right-to-left
    /// text a run is not one interval of x: each piece is made of the clusters of the run that
    /// touch on screen, so colours, underlines and backgrounds land on the run's own glyphs.
    pub(crate) fn decoration_spans(
        &self,
        runs: &[DecorationRun],
        wrap_boundaries: &[WrapBoundary],
    ) -> SmallVec<[DecorationSpan; 8]> {
        let ends = decoration_run_ends(runs);
        let row_starts: SmallVec<[Pixels; 4]> = wrap_boundaries
            .iter()
            .map(|b| self.runs[b.run_ix].glyphs[b.glyph_ix].position.x)
            .collect();
        let mut spans: SmallVec<[DecorationSpan; 8]> = SmallVec::new();
        for cluster in self.visual_clusters() {
            let Some(run) = decoration_run_at(&ends, cluster.start) else {
                continue;
            };
            let row = row_starts.partition_point(|&x| x <= cluster.left);
            match spans.last_mut() {
                Some(last) if last.row == row && last.run == run && last.right == cluster.left => {
                    last.right = cluster.right;
                }
                _ => spans.push(DecorationSpan {
                    row,
                    left: cluster.left,
                    right: cluster.right,
                    run,
                }),
            }
        }
        spans
    }

    pub(crate) fn bidi_line_ranges(
        &self,
        text: &str,
        wrap_width: Pixels,
        max_lines: Option<usize>,
    ) -> SmallVec<[Range<usize>; 2]> {
        let mut clusters = self.visual_clusters();
        clusters.sort_by_key(|c| c.start);
        let breaks: SmallVec<[usize; 16]> = LineWrapper::break_indices(text).collect();
        let mut lines = SmallVec::new();
        let mut start = 0;
        let mut width = px(0.);
        let mut candidate: Option<(usize, Pixels)> = None;
        for cluster in &clusters {
            let advance = cluster.right - cluster.left;
            if cluster.start > start && breaks.binary_search(&cluster.start).is_ok() {
                candidate = Some((cluster.start, width));
            }
            let blank = text
                .get(cluster.start..cluster.end)
                .is_some_and(|s| s.chars().all(char::is_whitespace));
            if !blank
                && cluster.start > start
                && width + advance > wrap_width
                && max_lines.is_none_or(|max| lines.len() + 1 < max)
            {
                let (at, before) = candidate.take().unwrap_or((cluster.start, width));
                lines.push(start..at);
                start = at;
                width -= before;
            }
            width += advance;
        }
        lines.push(start..text.len());
        lines
    }

    fn uses_visual_clusters(&self, text: &str) -> bool {
        !self.is_logically_ordered() || has_right_to_left_text(text)
    }

    /// [`LineLayout::x_for_index`], with `text` (the shaped text) to tell the direction of a
    /// right-to-left cluster that has no neighbour to tell it, like a lone Arabic letter.
    pub fn x_for_index_in(&self, text: &str, index: usize) -> Pixels {
        if self.uses_visual_clusters(text) {
            Self::cluster_x_for_index(&self.visual_clusters_in(Some(text)), self.len, self.width, index)
        } else {
            self.x_for_index(index)
        }
    }

    /// [`LineLayout::closest_index_for_x`], with the shaped `text` (see [`Self::x_for_index_in`]).
    pub fn closest_index_for_x_in(&self, text: &str, x: Pixels) -> usize {
        if self.uses_visual_clusters(text) {
            Self::cluster_closest_index_for_x(&self.visual_clusters_in(Some(text)), self.len, self.width, x)
        } else {
            self.closest_index_for_x(x)
        }
    }

    /// The horizontal spans, left to right, that cover the clusters of the byte `range`. A
    /// left-to-right line gives one span; a range crossing a direction change can give several.
    pub fn x_spans_for_range(&self, text: &str, range: Range<usize>) -> SmallVec<[Range<Pixels>; 2]> {
        let mut spans: SmallVec<[Range<Pixels>; 2]> = SmallVec::new();
        if range.start >= range.end {
            return spans;
        }
        if !self.uses_visual_clusters(text) {
            spans.push(self.x_for_index(range.start)..self.x_for_index(range.end));
            return spans;
        }
        for cluster in self.visual_clusters_in(Some(text)) {
            if cluster.start < range.start || cluster.start >= range.end {
                continue;
            }
            match spans.last_mut() {
                Some(last) if (cluster.left - last.end).abs() < px(0.5) => last.end = cluster.right,
                _ => spans.push(cluster.left..cluster.right),
            }
        }
        spans
    }

    /// The caret index one stop to the left (or right) of `index` on screen, for arrow keys on
    /// a line with right-to-left text. `None` when the line has none (move logically) or the
    /// caret is already at that edge of the line.
    pub fn visual_caret_step(&self, text: &str, index: usize, rightward: bool) -> Option<usize> {
        if !self.uses_visual_clusters(text) {
            return None;
        }
        let clusters = self.visual_clusters_in(Some(text));
        let from = Self::cluster_x_for_index(&clusters, self.len, self.width, index);
        let end = clusters
            .iter()
            .max_by_key(|c| c.start)
            .map_or(self.width, VisualCluster::trailing_x);
        clusters
            .iter()
            .map(|c| (c.leading_x(), c.start))
            .chain([(end, self.len)])
            .filter(|&(x, ix)| {
                ix != index
                    && if rightward {
                        x > from + px(0.5)
                    } else {
                        x < from - px(0.5)
                    }
            })
            .min_by(|a, b| {
                let (da, db) = ((a.0 - from).abs(), (b.0 - from).abs());
                da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
            })
            .map(|(_, ix)| ix)
    }

    fn cluster_x_for_index(clusters: &[VisualCluster], len: usize, width: Pixels, index: usize) -> Pixels {
        if index >= len {
            return clusters
                .iter()
                .max_by_key(|c| c.start)
                .map_or(width, VisualCluster::trailing_x);
        }
        clusters
            .iter()
            .filter(|c| c.start <= index)
            .max_by_key(|c| c.start)
            .or_else(|| clusters.iter().min_by_key(|c| c.start))
            .map_or(px(0.), VisualCluster::leading_x)
    }

    fn cluster_closest_index_for_x(clusters: &[VisualCluster], len: usize, width: Pixels, x: Pixels) -> usize {
        let end_x = clusters
            .iter()
            .max_by_key(|c| c.start)
            .map_or(width, VisualCluster::trailing_x);
        clusters
            .iter()
            .map(|c| (c.leading_x(), c.start))
            .chain([(end_x, len)])
            .fold((Pixels::MAX, len), |best, (edge, ix)| {
                let distance = (edge - x).abs();
                if distance < best.0 { (distance, ix) } else { best }
            })
            .1
    }

    pub(crate) fn bidi_x_for_index(&self, index: usize) -> Pixels {
        Self::cluster_x_for_index(&self.visual_clusters(), self.len, self.width, index)
    }

    pub(crate) fn bidi_index_for_x(&self, x: Pixels) -> Option<usize> {
        if x >= self.width {
            return None;
        }
        let clusters = self.visual_clusters();
        let hit = clusters
            .iter()
            .rev()
            .find(|c| c.left <= x)
            .or(clusters.first());
        Some(hit.map_or(0, |c| c.start))
    }

    pub(crate) fn bidi_closest_index_for_x(&self, x: Pixels) -> usize {
        Self::cluster_closest_index_for_x(&self.visual_clusters(), self.len, self.width, x)
    }

    pub(crate) fn bidi_font_run_for_index(&self, index: usize) -> Option<usize> {
        self.visual_clusters()
            .iter()
            .filter(|c| c.start <= index)
            .max_by_key(|c| c.start)
            .map(|c| c.run_ix)
    }
}

impl WrappedLineLayout {
    pub(crate) fn bidi_wrapped(&self) -> bool {
        !self.wrap_boundaries.is_empty() && !self.unwrapped_layout.is_logically_ordered()
    }

    pub(crate) fn bidi_lines(&self) -> SmallVec<[(usize, Pixels); 2]> {
        let mut lines: SmallVec<[(usize, Pixels); 2]> = SmallVec::new();
        lines.push((usize::MAX, px(0.)));
        let mut next = self.wrap_boundaries.iter().peekable();
        for (run_ix, run) in self.unwrapped_layout.runs.iter().enumerate() {
            for (glyph_ix, glyph) in run.glyphs.iter().enumerate() {
                if next.peek() == Some(&&WrapBoundary { run_ix, glyph_ix }) {
                    next.next();
                    lines.push((usize::MAX, glyph.position.x));
                }
                if let Some(line) = lines.last_mut() {
                    line.0 = line.0.min(glyph.index);
                }
            }
        }
        lines[0].0 = 0;
        for ix in (0..lines.len()).rev() {
            if lines[ix].0 == usize::MAX {
                lines[ix].0 = lines.get(ix + 1).map_or(self.unwrapped_layout.len, |l| l.0);
            }
        }
        lines
    }

    pub(crate) fn bidi_position_for_index(&self, index: usize, line_height: Pixels) -> Option<crate::Point<Pixels>> {
        let lines = self.bidi_lines();
        let len = self.unwrapped_layout.len;
        let line_ix = lines
            .iter()
            .enumerate()
            .rev()
            .find(|(_, (start, _))| *start <= index)
            .map_or(0, |(ix, _)| ix);
        if index > len {
            return None;
        }
        let x = self.unwrapped_layout.x_for_index(index) - lines[line_ix].1;
        Some(crate::point(x, line_height * line_ix as f32))
    }

    pub(crate) fn bidi_index_for_position(
        &self,
        position: crate::Point<Pixels>,
        line_height: Pixels,
        closest: bool,
    ) -> Result<usize, usize> {
        let lines = self.bidi_lines();
        let line_ix = (position.y / line_height) as usize;
        let Some(&(start, left)) = lines.get(line_ix) else {
            return Err(0);
        };
        let (end, right) = lines
            .get(line_ix + 1)
            .copied()
            .unwrap_or((self.unwrapped_layout.len, self.unwrapped_layout.width));
        let x = position.x + left;
        if x < left {
            return Err(start);
        }
        if x >= right {
            return Err(end);
        }
        if closest {
            Ok(self.unwrapped_layout.closest_index_for_x(x))
        } else {
            self.unwrapped_layout.index_for_x(x).ok_or(end)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FontId, GlyphId, ShapedGlyph, ShapedRun, point};

    fn layout(runs: &[&[(f32, usize)]], width: f32, len: usize) -> LineLayout {
        LineLayout {
            font_size: px(16.),
            width: px(width),
            ascent: px(12.),
            descent: px(4.),
            runs: runs
                .iter()
                .enumerate()
                .map(|(font, glyphs)| ShapedRun {
                    font_id: FontId(font),
                    glyphs: glyphs
                        .iter()
                        .map(|&(x, index)| ShapedGlyph {
                            id: GlyphId(1),
                            position: point(px(x), px(0.)),
                            index,
                            is_emoji: false,
                        })
                        .collect(),
                })
                .collect(),
            len,
        }
    }

    fn arabic() -> LineLayout {
        let text = "\u{0633}\u{0644}\u{0627}\u{0645}";
        assert_eq!(text.len(), 8);
        layout(&[&[(0., 6), (10., 4), (20., 2), (30., 0)]], 40., 8)
    }

    fn mixed() -> LineLayout {
        let text = "ab \u{0633}\u{0644} cd";
        assert_eq!(text.len(), 10);
        layout(
            &[
                &[(0., 0), (10., 1), (20., 2)],
                &[(30., 5), (40., 3)],
                &[(50., 7), (60., 8), (70., 9)],
            ],
            80.,
            10,
        )
    }

    fn styles(lens: &[u32]) -> Vec<DecorationRun> {
        lens.iter()
            .map(|&len| DecorationRun {
                len,
                color: crate::black(),
                background_color: None,
                underline: None,
                strikethrough: None,
            })
            .collect()
    }

    fn spans(line: &LineLayout, lens: &[u32], wraps: &[WrapBoundary]) -> Vec<(usize, f32, f32, usize)> {
        line.decoration_spans(&styles(lens), wraps)
            .into_iter()
            .map(|s| (s.row, f32::from(s.left), f32::from(s.right), s.run))
            .collect()
    }

    #[test]
    fn paragraph_direction_comes_from_the_first_strong_character() {
        assert!(starts_right_to_left("\u{0633} abc"));
        assert!(starts_right_to_left("12 \u{0633} abc"));
        assert!(!starts_right_to_left("abc \u{0633}"));
        assert!(!starts_right_to_left("12 :"));
    }

    #[test]
    fn a_glyph_takes_the_run_that_holds_its_index() {
        let ends = decoration_run_ends(&styles(&[3, 4, 3]));
        assert_eq!(ends.as_slice(), &[3, 7, 10]);
        assert_eq!(decoration_run_at(&ends, 0), Some(0));
        assert_eq!(decoration_run_at(&ends, 3), Some(1));
        assert_eq!(decoration_run_at(&ends, 9), Some(2));
        assert_eq!(decoration_run_at(&ends, 10), None);
    }

    #[test]
    fn decorations_of_a_right_to_left_run_follow_its_glyphs() {
        assert_eq!(spans(&arabic(), &[4, 4], &[]), vec![(0, 0., 20., 1), (0, 20., 40., 0)]);
        assert_eq!(
            spans(&mixed(), &[3, 4, 3], &[]),
            vec![(0, 0., 30., 0), (0, 30., 50., 1), (0, 50., 80., 2)]
        );
        assert_eq!(
            spans(&mixed(), &[4, 6], &[]),
            vec![(0, 0., 30., 0), (0, 30., 40., 1), (0, 40., 50., 0), (0, 50., 80., 1)]
        );
    }

    #[test]
    fn decorations_of_a_wrapped_right_to_left_line_stay_on_their_row() {
        let line = layout(&[&[(0., 2), (10., 0)], &[(20., 7), (30., 5)]], 40., 9);
        let wraps = [WrapBoundary { run_ix: 1, glyph_ix: 0 }];
        assert_eq!(spans(&line, &[5, 4], &wraps), vec![(0, 0., 20., 0), (1, 20., 40., 1)]);
        assert_eq!(spans(&line, &[9], &wraps), vec![(0, 0., 20., 0), (1, 20., 40., 0)]);
    }

    #[test]
    fn left_to_right_runs_keep_the_advance_order() {
        let xs: Vec<f32> = glyph_run_positions(5., false, [(10., 0.), (0., -3.), (7., 1.)]).collect();
        assert_eq!(xs, vec![5., 12., 16.]);
    }

    #[test]
    fn right_to_left_runs_start_at_their_right_edge() {
        let xs: Vec<f32> = glyph_run_positions(30., true, [(10., 0.), (8., 0.), (12., 0.)]).collect();
        assert_eq!(xs, vec![20., 12., 0.]);
        let marks: Vec<f32> = glyph_run_positions(30., true, [(10., 0.), (0., 2.)]).collect();
        assert_eq!(marks, vec![20., 18.]);
    }

    #[test]
    fn ordering_detects_right_to_left_glyphs() {
        assert!(layout(&[&[(0., 0), (10., 1)], &[(20., 2)]], 30., 3).is_logically_ordered());
        assert!(!arabic().is_logically_ordered());
        assert!(!mixed().is_logically_ordered());
    }

    #[test]
    fn caret_of_a_right_to_left_word_moves_left() {
        let line = arabic();
        let xs: Vec<f32> = [0, 2, 4, 6, 8]
            .into_iter()
            .map(|ix| f32::from(line.x_for_index(ix)))
            .collect();
        assert_eq!(xs, vec![40., 30., 20., 10., 0.]);
    }

    #[test]
    fn hit_testing_a_right_to_left_word() {
        let line = arabic();
        assert_eq!(line.index_for_x(px(35.)), Some(0));
        assert_eq!(line.index_for_x(px(5.)), Some(6));
        assert_eq!(line.index_for_x(px(40.)), None);
        assert_eq!(line.closest_index_for_x(px(38.)), 0);
        assert_eq!(line.closest_index_for_x(px(2.)), 8);
        assert_eq!(line.closest_index_for_x(px(21.)), 4);
    }

    #[test]
    fn mixed_line_keeps_each_run_direction() {
        let line = mixed();
        assert_eq!(f32::from(line.x_for_index(0)), 0.);
        assert_eq!(f32::from(line.x_for_index(2)), 20.);
        assert_eq!(f32::from(line.x_for_index(3)), 50.);
        assert_eq!(f32::from(line.x_for_index(5)), 40.);
        assert_eq!(f32::from(line.x_for_index(7)), 50.);
        assert_eq!(f32::from(line.x_for_index(10)), 80.);
        assert_eq!(line.index_for_x(px(45.)), Some(3));
        assert_eq!(line.index_for_x(px(33.)), Some(5));
        assert_eq!(line.closest_index_for_x(px(29.)), 2);
        assert_eq!(line.closest_index_for_x(px(52.)), 3);
        assert_eq!(line.font_id_for_index(4), Some(FontId(1)));
        assert_eq!(line.font_id_for_index(8), Some(FontId(2)));
    }

    #[test]
    fn right_to_left_paragraph_with_latin_on_the_left() {
        let text = "\u{0633}\u{0644} ab";
        assert_eq!(text.len(), 7);
        let line = layout(&[&[(0., 5), (10., 6)], &[(20., 4), (30., 2), (40., 0)]], 50., 7);
        assert_eq!(f32::from(line.x_for_index(0)), 50.);
        assert_eq!(f32::from(line.x_for_index(5)), 0.);
        assert_eq!(f32::from(line.x_for_index(6)), 10.);
        assert_eq!(line.index_for_x(px(12.)), Some(6));
        assert_eq!(line.closest_index_for_x(px(49.)), 0);
    }

    #[test]
    fn right_to_left_run_stored_in_logical_order() {
        let line = layout(&[&[(30., 0), (20., 2), (10., 4), (0., 6)]], 40., 8);
        assert!(!line.is_logically_ordered());
        assert_eq!(f32::from(line.x_for_index(0)), 40.);
        assert_eq!(f32::from(line.x_for_index(4)), 20.);
        assert_eq!(f32::from(line.x_for_index(8)), 0.);
        assert_eq!(line.index_for_x(px(35.)), Some(0));
        assert_eq!(line.closest_index_for_x(px(1.)), 8);
    }

    #[test]
    fn ligature_clusters_share_one_box() {
        let line = layout(&[&[(0., 4), (0., 4), (12., 0)]], 24., 6);
        let clusters = line.visual_clusters();
        assert_eq!(clusters.len(), 2);
        assert_eq!((clusters[0].start, clusters[0].end), (4, 6));
        assert_eq!((clusters[1].start, clusters[1].end), (0, 4));
        assert_eq!(f32::from(line.x_for_index(4)), 12.);
        assert_eq!(f32::from(line.x_for_index(5)), 12.);
    }

    #[test]
    fn a_lone_right_to_left_letter_takes_its_direction_from_the_text() {
        let line = layout(&[&[(0., 0)]], 10., 2);
        assert_eq!(f32::from(line.x_for_index(2)), 10.);
        assert_eq!(f32::from(line.x_for_index_in("\u{0645}", 2)), 0.);
        assert_eq!(f32::from(line.x_for_index_in("\u{0645}", 0)), 10.);
        assert_eq!(line.closest_index_for_x_in("\u{0645}", px(2.)), 2);
        let latin = layout(&[&[(0., 0)]], 10., 1);
        assert_eq!(f32::from(latin.x_for_index_in("m", 1)), 10.);
    }

    #[test]
    fn spans_follow_the_visual_clusters() {
        let text = "ab \u{0633}\u{0644} cd";
        let spans = |range: Range<usize>| -> Vec<(f32, f32)> {
            mixed()
                .x_spans_for_range(text, range)
                .into_iter()
                .map(|span| (f32::from(span.start), f32::from(span.end)))
                .collect()
        };
        assert_eq!(spans(1..5), vec![(10., 30.), (40., 50.)]);
        assert_eq!(spans(3..7), vec![(30., 50.)]);
        assert_eq!(spans(0..10), vec![(0., 80.)]);
        assert!(spans(4..4).is_empty());
        let arabic_spans: Vec<(f32, f32)> = arabic()
            .x_spans_for_range("\u{0633}\u{0644}\u{0627}\u{0645}", 2..6)
            .into_iter()
            .map(|span| (f32::from(span.start), f32::from(span.end)))
            .collect();
        assert_eq!(arabic_spans, vec![(10., 30.)]);
    }

    #[test]
    fn caret_steps_follow_the_screen() {
        let text = "\u{0633}\u{0644}\u{0627}\u{0645}";
        let line = arabic();
        assert_eq!(line.visual_caret_step(text, 0, false), Some(2));
        assert_eq!(line.visual_caret_step(text, 6, false), Some(8));
        assert_eq!(line.visual_caret_step(text, 8, false), None);
        assert_eq!(line.visual_caret_step(text, 8, true), Some(6));
        assert_eq!(line.visual_caret_step(text, 0, true), None);
        let latin = layout(&[&[(0., 0), (10., 1)]], 20., 2);
        assert_eq!(latin.visual_caret_step("ab", 1, true), None);
    }

    #[test]
    fn right_to_left_paragraph_breaks_in_logical_order() {
        let text = "\u{0633}\u{0644} \u{0627}\u{0645}";
        assert_eq!(text.len(), 9);
        let line = layout(&[&[(0., 7), (10., 5), (20., 4), (30., 2), (40., 0)]], 50., 9);
        let lines: Vec<_> = line.bidi_line_ranges(text, px(30.), None).into_iter().collect();
        assert_eq!(lines, vec![0..5, 5..9]);
        let one: Vec<_> = line.bidi_line_ranges(text, px(60.), None).into_iter().collect();
        assert_eq!(one, vec![0..9]);
        let clamped: Vec<_> = line.bidi_line_ranges(text, px(15.), Some(1)).into_iter().collect();
        assert_eq!(clamped, vec![0..9]);
    }

    #[test]
    fn wrapped_right_to_left_lines_hit_test_per_row() {
        let unwrapped = layout(&[&[(0., 2), (10., 0)], &[(20., 6), (30., 4)]], 40., 8);
        let wrapped = WrappedLineLayout {
            unwrapped_layout: std::sync::Arc::new(unwrapped),
            wrap_boundaries: smallvec::smallvec![WrapBoundary { run_ix: 1, glyph_ix: 0 }],
            wrap_width: Some(px(25.)),
        };
        assert!(wrapped.bidi_wrapped());
        let lines: Vec<_> = wrapped.bidi_lines().into_iter().map(|(ix, x)| (ix, f32::from(x))).collect();
        assert_eq!(lines, vec![(0, 0.), (4, 20.)]);
        let lh = px(20.);
        let first = wrapped.position_for_index(0, lh).unwrap();
        assert_eq!((f32::from(first.x), f32::from(first.y)), (20., 0.));
        let start_of_second = wrapped.position_for_index(4, lh).unwrap();
        assert_eq!((f32::from(start_of_second.x), f32::from(start_of_second.y)), (20., 20.));
        let end = wrapped.position_for_index(8, lh).unwrap();
        assert_eq!((f32::from(end.x), f32::from(end.y)), (0., 20.));
        assert_eq!(wrapped.index_for_position(crate::point(px(15.), px(5.)), lh), Ok(0));
        assert_eq!(wrapped.index_for_position(crate::point(px(10.), px(25.)), lh), Ok(4));
    }

    #[test]
    #[ignore = "timing probe"]
    fn hit_testing_cost() {
        use std::{hint::black_box, time::Instant};
        let ltr: Vec<(f32, usize)> = (0..200).map(|i| (i as f32 * 7., i)).collect();
        let line = layout(&[&ltr], 1400., 200);
        let rtl: Vec<(f32, usize)> = (0..200).map(|i| (i as f32 * 7., 398 - 2 * i)).collect();
        let rtl_line = layout(&[&rtl], 1400., 400);
        let old_x_for_index = |line: &LineLayout, index: usize| {
            for run in &line.runs {
                for glyph in &run.glyphs {
                    if glyph.index >= index {
                        return glyph.position.x;
                    }
                }
            }
            line.width
        };
        let rounds = 2_000;
        let time = |f: &dyn Fn(usize) -> Pixels| {
            let started = Instant::now();
            for _ in 0..rounds {
                for index in (0..200).step_by(5) {
                    black_box(f(black_box(index)));
                }
            }
            started.elapsed().as_nanos() as f64 / (rounds * 40) as f64
        };
        let (mut old, mut new, mut bidi) = (f64::MAX, f64::MAX, f64::MAX);
        for _ in 0..7 {
            old = old.min(time(&|ix| old_x_for_index(&line, ix)));
            new = new.min(time(&|ix| line.x_for_index(ix)));
            bidi = bidi.min(time(&|ix| rtl_line.x_for_index(ix * 2)));
        }
        eprintln!("x_for_index on a 200-glyph line: upstream {old:.1} ns, patched LTR {new:.1} ns, RTL {bidi:.1} ns");
    }
}
