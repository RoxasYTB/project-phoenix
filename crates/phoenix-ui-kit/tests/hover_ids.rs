use gpui::{AnyElement, App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, IntoElement, LayoutId, Modifiers, Pixels, Window, div, point, prelude::*, px};
use phoenix_ui_kit::a11y::keyed;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

type Underlined = Rc<RefCell<BTreeMap<&'static str, bool>>>;

struct TextProbe(&'static str, Underlined);

impl IntoElement for TextProbe {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl Element for TextProbe {
    type RequestLayoutState = ();
    type PrepaintState = ();
    fn id(&self) -> Option<ElementId> {
        None
    }
    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }
    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, ()) {
        self.1.borrow_mut().insert(self.0, window.text_style().underline.is_some());
        (window.request_layout(gpui::Style::default(), [], cx), ())
    }
    fn prepaint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, _: &mut (), _: &mut Window, _: &mut App) {}
    fn paint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, _: &mut (), _: &mut (), _: &mut Window, _: &mut App) {}
}

struct Scene(Underlined);

fn row(name: &'static str, seen: &Underlined, id: Option<&'static str>, group: bool) -> AnyElement {
    let base = div().w(px(20.)).h(px(20.)).debug_selector(move || name.into());
    let probe = TextProbe(name, seen.clone());
    let style = |s: gpui::StyleRefinement| s.w(px(50.)).underline();
    match (id, group) {
        (None, false) => base.hover(style).child(probe).into_any_element(),
        (Some(id), false) => base.id(id).hover(style).child(probe).into_any_element(),
        (None, true) => base.group_hover(name, style).child(probe).into_any_element(),
        (Some(id), true) => base.id(id).group_hover(name, style).child(probe).into_any_element(),
    }
}

fn grouped(name: &'static str, seen: &Underlined, id: Option<&'static str>) -> gpui::Div {
    div().group(name).child(row(name, seen, id, true))
}

impl gpui::Render for Scene {
    fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
        let s = &self.0;
        div()
            .flex()
            .flex_col()
            .items_start()
            .child(row("bare", s, None, false))
            .child(row("own", s, Some("own"), false))
            .child(grouped("group-bare", s, None))
            .child(grouped("group-own", s, Some("group-own")))
            .child(row("first", s, Some("first"), false))
            .child(row("second", s, Some("second"), false))
            .child(keyed(("embed", 0usize), row("embed-0", s, Some("title"), false)))
            .child(keyed(("embed", 1usize), row("embed-1", s, Some("title"), false)))
    }
}

const ROWS: [&str; 8] = ["bare", "own", "group-bare", "group-own", "first", "second", "embed-0", "embed-1"];

#[gpui::test]
fn hover_layout_and_text_need_a_distinct_element_id(cx: &mut gpui::TestAppContext) {
    let seen: Underlined = Default::default();
    let probes = seen.clone();
    let (_, cx) = cx.add_window_view(move |_, _| Scene(probes));
    cx.run_until_parked();
    for target in ROWS {
        cx.simulate_mouse_move(point(px(390.), px(390.)), None, Modifiers::none());
        cx.update(|w, _| w.refresh());
        cx.run_until_parked();
        let at = cx.debug_bounds(target).unwrap().center();
        cx.simulate_mouse_move(at, None, Modifiers::none());
        cx.run_until_parked();
        cx.update(|w, _| w.refresh());
        cx.run_until_parked();
        for name in ROWS {
            let applies = name == target && !name.ends_with("bare");
            let width = cx.debug_bounds(name).unwrap().size.width;
            assert_eq!(width, px(if applies { 50. } else { 20. }), "{name} while hovering {target}");
            assert_eq!(seen.borrow()[name], applies, "{name} while hovering {target}");
        }
    }
}
