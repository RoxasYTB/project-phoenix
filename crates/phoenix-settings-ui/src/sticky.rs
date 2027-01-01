use gpui::{AnyElement, App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, IntoElement, LayoutId, Pixels, Style, Window, point, px};

pub(crate) fn pinned(head_top: f32, head_height: f32, end: f32, view_top: f32) -> f32 {
    (view_top - head_top).min(end - head_height - head_top).max(0.)
}

pub struct Sticky {
    head: AnyElement,
    body: AnyElement,
}

impl Sticky {
    pub fn new(head: impl IntoElement, body: impl IntoElement) -> Self {
        Self { head: head.into_any_element(), body: body.into_any_element() }
    }
}

impl IntoElement for Sticky {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for Sticky {
    type RequestLayoutState = LayoutId;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, LayoutId) {
        let head = self.head.request_layout(window, cx);
        let body = self.body.request_layout(window, cx);
        let style = Style { display: gpui::Display::Flex, flex_direction: gpui::FlexDirection::Column, ..Style::default() };
        (window.request_layout(style, [head, body], cx), head)
    }

    fn prepaint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, bounds: Bounds<Pixels>, head: &mut LayoutId, window: &mut Window, cx: &mut App) {
        let head = window.layout_bounds(*head);
        let view_top = window.content_mask().bounds.origin.y;
        let shift = pinned(f32::from(head.origin.y), f32::from(head.size.height), f32::from(bounds.bottom()), f32::from(view_top));
        self.body.prepaint(window, cx);
        window.with_element_offset(point(px(0.), px(shift)), |window| self.head.prepaint(window, cx));
    }

    fn paint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, _: &mut LayoutId, _: &mut (), window: &mut Window, cx: &mut App) {
        self.body.paint(window, cx);
        self.head.paint(window, cx);
    }
}
