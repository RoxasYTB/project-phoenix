use gpui::{AbsoluteLength, Bounds, Hsla, Pixels, Styled as _, StyleRefinement};

static ENABLED: std::sync::OnceLock<fn() -> bool> = std::sync::OnceLock::new();

thread_local! {
    static TAGS: std::cell::RefCell<Vec<Node>> = const { std::cell::RefCell::new(Vec::new()) };
    static SEQ: std::cell::RefCell<std::collections::HashMap<&'static str, usize>> = std::cell::RefCell::new(std::collections::HashMap::new());
    static TEXTS: std::cell::RefCell<std::collections::HashMap<String, String>> = std::cell::RefCell::new(std::collections::HashMap::new());
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct NodeStyle {
    pub background: Option<Hsla>,
    pub color: Option<Hsla>,
    pub font_size: Option<f32>,
    pub font_weight: Option<f32>,
    pub font_family: Option<String>,
    pub radius: Option<f32>,
    pub opacity: Option<f32>,
}

#[derive(Clone, Debug)]
pub struct Node {
    pub id: String,
    pub role: Option<&'static str>,
    pub bounds: Bounds<Pixels>,
    pub style: NodeStyle,
}

pub const LAYERS: &str = "root-layers";

pub fn set_enabled(f: fn() -> bool) {
    let _ = ENABLED.set(f);
}

pub fn enabled() -> bool {
    ENABLED.get().is_some_and(|f| f())
}

struct Own {
    background: Option<Hsla>,
    radius: Option<AbsoluteLength>,
    opacity: Option<f32>,
    border: [Option<AbsoluteLength>; 4],
}

fn own(s: &StyleRefinement) -> Own {
    Own {
        background: s.background.as_ref().and_then(|f| f.color()).and_then(|b| b.as_solid()),
        radius: {
            let r = &s.corner_radii;
            (r.top_left.is_some() || r.top_right.is_some() || r.bottom_left.is_some() || r.bottom_right.is_some()).then(|| r.top_left.unwrap_or(AbsoluteLength::Pixels(Pixels::ZERO)))
        },
        opacity: s.opacity,
        border: [s.border_widths.top, s.border_widths.right, s.border_widths.bottom, s.border_widths.left],
    }
}

fn outer(bounds: Bounds<Pixels>, border: [Option<AbsoluteLength>; 4], rem: Pixels) -> Bounds<Pixels> {
    let [t, r, b, l] = border.map(|w| w.map_or(Pixels::ZERO, |w| w.to_pixels(rem)));
    Bounds::new(gpui::point(bounds.origin.x - l, bounds.origin.y - t), gpui::size(bounds.size.width + l + r, bounds.size.height + t + b))
}

fn record(id: String, role: Option<&'static str>, own: Own, bounds: Bounds<Pixels>, window: &gpui::Window) {
    let rem = window.rem_size();
    let bounds = outer(bounds, own.border, rem);
    let text = window.text_style();
    let style = NodeStyle {
        background: own.background,
        color: Some(text.color),
        font_size: Some(f32::from(text.font_size.to_pixels(rem))),
        font_weight: Some(text.font_weight.0),
        font_family: Some(text.font_family.to_string()),
        radius: own.radius.map(|r| f32::from(r.to_pixels(rem))),
        opacity: own.opacity,
    };
    TAGS.with(|t| t.borrow_mut().push(Node { id, role, bounds, style }));
}

pub trait Tag: gpui::ParentElement + gpui::Styled + Sized {
    fn tag(self, id: impl FnOnce() -> String) -> Self {
        self.node_as(None, id)
    }

    fn node(self, role: &'static str, id: impl FnOnce() -> String) -> Self {
        self.node_as(Some(role), id)
    }

    fn node_opt(self, role: &'static str, id: Option<String>) -> Self {
        match id {
            Some(id) => self.node_as(Some(role), || id),
            None => self,
        }
    }

    fn node_as(mut self, role: Option<&'static str>, id: impl FnOnce() -> String) -> Self {
        if !enabled() {
            return self;
        }
        let id = id();
        let own = own(self.style());
        self.child(gpui::canvas(move |b, w, _| record(id, role, own, b, w), |_, _, _, _| {}).absolute().top_0().left_0().size_full())
    }
}

impl<T: gpui::ParentElement + gpui::Styled> Tag for T {}

pub fn id_for(f: impl FnOnce() -> String) -> Option<String> {
    enabled().then(f)
}

pub fn seq(prefix: &'static str) -> Option<String> {
    enabled().then(|| {
        let n = SEQ.with(|m| {
            let mut m = m.borrow_mut();
            let n = m.entry(prefix).or_insert(0);
            *n += 1;
            *n
        });
        format!("{prefix}-{n}")
    })
}

pub fn slug(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars().flat_map(char::to_lowercase) {
        if ch.is_alphanumeric() {
            out.push(ch);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    out
}

pub fn nodes() -> Vec<Node> {
    TAGS.with(|t| t.borrow().clone())
}

pub fn tags() -> Vec<(String, Bounds<Pixels>)> {
    TAGS.with(|t| t.borrow().iter().map(|n| (n.id.clone(), n.bounds)).collect())
}

pub fn note_text(id: &str, text: &str) {
    TEXTS.with(|t| t.borrow_mut().insert(id.to_owned(), text.to_owned()));
}

pub fn text_of(id: &str) -> Option<String> {
    TEXTS.with(|t| t.borrow().get(id).cloned())
}

pub fn clear() {
    TAGS.with(|t| t.borrow_mut().clear());
    TEXTS.with(|t| t.borrow_mut().clear());
    SEQ.with(|m| m.borrow_mut().clear());
}

pub fn css_color(c: Hsla) -> String {
    let r = c.to_rgb();
    let ch = |v: f32| (v.clamp(0., 1.) * 255.).round() as u8;
    if r.a >= 0.999 {
        format!("rgb({}, {}, {})", ch(r.r), ch(r.g), ch(r.b))
    } else {
        format!("rgba({}, {}, {}, {})", ch(r.r), ch(r.g), ch(r.b), (r.a * 1000.).round() / 1000.)
    }
}

pub fn css_px(v: f32) -> String {
    let v = (v * 100.).round() / 100.;
    format!("{v}px")
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Styled, div, px, rgb};

    #[test]
    fn colours_print_like_computed_css() {
        assert_eq!(css_color(rgb(0x5865f2).into()), "rgb(88, 101, 242)");
        assert_eq!(css_color(gpui::hsla(0., 0., 0., 0.5)), "rgba(0, 0, 0, 0.5)");
        assert_eq!(css_px(16.), "16px");
        assert_eq!(css_px(13.333_33), "13.33px");
    }

    #[test]
    fn bordered_nodes_report_their_border_box() {
        let mut d = div().border_1();
        let o = own(gpui::Styled::style(&mut d));
        let b = outer(Bounds::new(gpui::point(px(1029.), px(42.)), gpui::size(px(242.), px(30.))), o.border, px(16.));
        assert_eq!(b, Bounds::new(gpui::point(px(1028.), px(41.)), gpui::size(px(244.), px(32.))));
        let mut p = div();
        let plain = own(gpui::Styled::style(&mut p));
        let b = outer(Bounds::new(gpui::point(px(5.), px(6.)), gpui::size(px(7.), px(8.))), plain.border, px(16.));
        assert_eq!(b, Bounds::new(gpui::point(px(5.), px(6.)), gpui::size(px(7.), px(8.))));
    }

    #[test]
    fn own_style_reads_background_radius_and_opacity() {
        let mut d = div().bg(rgb(0x2b2d31)).rounded(px(8.)).opacity(0.5);
        let o = own(gpui::Styled::style(&mut d));
        assert_eq!(o.background.map(css_color).as_deref(), Some("rgb(43, 45, 49)"));
        assert_eq!(o.radius, Some(AbsoluteLength::Pixels(px(8.))));
        assert_eq!(o.opacity, Some(0.5));
        let mut plain = div();
        let o = own(gpui::Styled::style(&mut plain));
        assert!(o.background.is_none() && o.radius.is_none() && o.opacity.is_none());
        let mut bl = div().rounded_bl(px(8.));
        assert_eq!(own(gpui::Styled::style(&mut bl)).radius, Some(AbsoluteLength::Pixels(Pixels::ZERO)));
        let mut t = div().rounded_t(px(4.));
        assert_eq!(own(gpui::Styled::style(&mut t)).radius, Some(AbsoluteLength::Pixels(px(4.))));
    }

    #[test]
    fn slugs_are_stable_ids() {
        assert_eq!(slug("Show Embeds & Link Previews"), "show-embeds-link-previews");
        assert_eq!(slug("  Thème  "), "thème");
        assert_eq!(slug("---"), "");
    }

    #[test]
    #[ignore = "timing benchmark, run with --ignored"]
    fn disabled_nodes_add_only_a_flag_check() {
        if enabled() {
            return;
        }
        let n = 200_000;
        let t = std::time::Instant::now();
        for i in 0..n {
            std::hint::black_box(div().w(px(i as f32)));
        }
        let plain = t.elapsed();
        let t = std::time::Instant::now();
        for i in 0..n {
            std::hint::black_box(div().w(px(i as f32)).node("button", || format!("button-{i}")).node_opt("row", id_for(|| format!("row-{i}"))));
        }
        let tagged = t.elapsed();
        let extra = (tagged.as_nanos() as f64 - plain.as_nanos() as f64) / n as f64;
        eprintln!("plain {:?}, tagged {:?}, extra {extra:.1} ns per element", plain, tagged);
        assert!(extra < 500., "{extra} ns per element");
    }

    #[test]
    fn tagging_is_free_when_automation_is_off() {
        if !enabled() {
            let mut called = false;
            let _ = div().tag(|| {
                called = true;
                "x".into()
            });
            assert!(!called);
            assert!(id_for(|| unreachable!()).is_none());
            assert!(nodes().is_empty());
        }
    }
}
