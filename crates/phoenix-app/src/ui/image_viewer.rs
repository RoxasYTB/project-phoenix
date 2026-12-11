use crate::theme::z;
use gpui::{AnyElement, App, FontWeight, MouseButton, ParentElement, Pixels, Point, SharedString, Styled, Window, div, img, prelude::*, px};

use crate::{
    media::{self, MediaState},
    theme::generated::idx,
    ui::chat::tk,
};

const SCRIM_LIGHTBOX: f32 = 235. / 255.;
const ZOOM_SCALE: f32 = 2.5;
const CLICK_SLOP_SQ: f32 = 400.;

#[derive(Default)]
struct Zoom {
    key: SharedString,
    zoomed: bool,
    x: f32,
    y: f32,
    press: Option<Point<Pixels>>,
    last: Point<Pixels>,
    base: (f32, f32),
    viewport: (f32, f32),
}

impl gpui::Global for Zoom {}

pub fn clamp_offset(size: (f32, f32), viewport: (f32, f32), offset: (f32, f32), delta: (f32, f32)) -> (f32, f32) {
    let axis = |len: f32, view: f32, o: f32, d: f32| {
        if len <= view {
            return o;
        }
        let (start, end) = ((view - len) / 2. + o, (view + len) / 2. + o);
        if start + d > 0. {
            (len - view) / 2.
        } else if end + d < view {
            (view - len) / 2.
        } else {
            o + d
        }
    };
    (axis(size.0, viewport.0, offset.0, delta.0), axis(size.1, viewport.1, offset.1, delta.1))
}

fn zoom(cx: &mut App) -> &mut Zoom {
    cx.default_global::<Zoom>()
}

fn zoomed_size(z: &Zoom) -> (f32, f32) {
    (z.base.0 * ZOOM_SCALE, z.base.1 * ZOOM_SCALE)
}

fn set_zoomed(cx: &mut App, on: bool, at: Option<Point<Pixels>>) {
    let z = zoom(cx);
    z.zoomed = on;
    z.press = None;
    (z.x, z.y) = (0., 0.);
    if let (true, Some(p)) = (on, at) {
        let (dx, dy) = (f32::from(p.x) - z.viewport.0 / 2., f32::from(p.y) - z.viewport.1 / 2.);
        (z.x, z.y) = clamp_offset(zoomed_size(z), z.viewport, (0., 0.), (-dx * (ZOOM_SCALE - 1.), -dy * (ZOOM_SCALE - 1.)));
    }
    cx.refresh_windows();
}

fn pan(cx: &mut App, dx: f32, dy: f32) {
    let z = zoom(cx);
    if !z.zoomed {
        return;
    }
    (z.x, z.y) = clamp_offset(zoomed_size(z), z.viewport, (z.x, z.y), (dx, dy));
    cx.refresh_windows();
}

fn zoomable_image(url: SharedString, w: f32, h: f32, cx: &mut App) -> AnyElement {
    let z = cx.default_global::<Zoom>();
    let (zoomed, x, y, (vw, vh)) = (z.zoomed, z.x, z.y, z.viewport);
    let (iw, ih) = if zoomed { (w * ZOOM_SCALE, h * ZOOM_SCALE) } else { (w, h) };
    div()
        .absolute()
        .left(px((vw - iw) / 2. + x))
        .top(px((vh - ih) / 2. + y))
        .child(
            img(url)
                .id("image-viewer-img")
                .w(px(iw))
                .h(px(ih))
                .object_fit(gpui::ObjectFit::Contain)
                .cursor(if zoomed { gpui::CursorStyle::OpenHand } else { gpui::CursorStyle::PointingHand })
                .on_click(|_, _, cx| cx.stop_propagation())
                .on_mouse_down(MouseButton::Left, |ev, _, cx| {
                    let z = zoom(cx);
                    if z.zoomed {
                        z.press = Some(ev.position);
                        z.last = ev.position;
                    }
                })
                .on_mouse_up(MouseButton::Left, |ev, _, cx| {
                    let z = zoom(cx);
                    if !z.zoomed {
                        set_zoomed(cx, true, Some(ev.position));
                        return;
                    }
                    let small = z.press.take().is_some_and(|p| {
                        let (dx, dy) = (f32::from(ev.position.x - p.x), f32::from(ev.position.y - p.y));
                        dx * dx + dy * dy < CLICK_SLOP_SQ
                    });
                    if small {
                        set_zoomed(cx, false, None);
                    }
                })
                .on_mouse_up_out(MouseButton::Left, |_, _, cx| zoom(cx).press = None)
                .on_mouse_move(|ev, _, cx| {
                    let z = zoom(cx);
                    if z.press.is_none() || ev.pressed_button != Some(MouseButton::Left) {
                        return;
                    }
                    let d = ev.position - z.last;
                    z.last = ev.position;
                    pan(cx, f32::from(d.x), f32::from(d.y));
                })
                .on_scroll_wheel(|ev, _, cx| {
                    if ev.modifiers.control {
                        return;
                    }
                    let d = ev.delta.pixel_delta(px(20.));
                    pan(cx, f32::from(d.x), f32::from(d.y));
                }),
        )
        .into_any_element()
}

fn action(id: &'static str, icon: &str) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .size(z(32.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(z(8.))
        .cursor_pointer()
        .group(id)
        .hover(|s| s.bg(tk(idx::INTERACTIVE_BACKGROUND_HOVER)))
        .child(
            gpui::svg()
                .path(crate::icons::path(icon))
                .size(z(16.))
                .text_color(tk(idx::INTERACTIVE_TEXT_DEFAULT))
                .group_hover(id, |s| s.text_color(tk(idx::INTERACTIVE_TEXT_HOVER))),
        )
}

pub fn render(window: &mut Window, cx: &mut App) -> Option<AnyElement> {
    let v = cx.try_global::<MediaState>()?.viewer.clone()?;
    let vp = window.viewport_size();
    let (area_w, area_h) = media::viewer_area(v.width, v.height, f32::from(vp.width), f32::from(vp.height), f32::from(z(1.)));
    let (w, h) = media::fit(v.width, v.height, area_w.max(1.), area_h.max(1.));
    let original = v.original.clone();
    let save = v.original.clone();
    let zoomed = {
        let z = zoom(cx);
        if z.key != v.url {
            *z = Zoom { key: v.url.clone(), ..Zoom::default() };
        }
        z.base = (w, h);
        z.viewport = (f32::from(vp.width), f32::from(vp.height));
        z.zoomed
    };

    let author = v.author.clone().map(|a| {
        div()
            .flex()
            .items_center()
            .gap(z(12.))
            .min_w_0()
            .child(crate::ui::avatar(a.user.as_ref(), 40.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(z(16.))
                            .line_height(z(22.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(a.color)
                            .whitespace_nowrap()
                            .child(a.name),
                    )
                    .child(
                        div()
                            .text_size(z(12.))
                            .line_height(z(16.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(tk(idx::TEXT_MUTED))
                            .child(a.time),
                    ),
            )
    });

    let actions = div()
        .id("viewer-actions")
        .flex()
        .items_center()
        .gap(z(4.))
        .p(z(3.))
        .rounded(z(12.))
        .bg(tk(idx::BACKGROUND_SURFACE_HIGHEST))
        .border_1()
        .border_color(tk(idx::BORDER_SUBTLE))
        .on_click(|_, _, cx| cx.stop_propagation())
        .when(v.video.is_none(), |d| {
            d.child(action("viewer-zoom", if zoomed { "viewer/zoom-out" } else { "viewer/zoom" }).on_click(move |_, _, cx| {
                cx.stop_propagation();
                set_zoomed(cx, !zoomed, None);
            }))
        })
        .child(action("viewer-forward", "chat/forwarded"))
        .child(action("viewer-save", "download").on_click(move |_, _, cx| {
            cx.stop_propagation();
            cx.open_url(&save);
        }))
        .child(action("viewer-open", "viewer/open").on_click(move |_, _, cx| {
            cx.stop_propagation();
            cx.open_url(&original);
        }))
        .child(action("viewer-more", "more-horizontal").on_click(|ev, w, cx| {
            cx.stop_propagation();
            crate::ui::extra_menus::open(crate::ui::extra_menus::Target::Viewer, ev.position(), w);
        }));

    let close = div()
        .id("viewer-close")
        .absolute()
        .right_0()
        .top_0()
        .size(z(40.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(z(12.))
        .bg(tk(idx::BACKGROUND_SURFACE_HIGHEST))
        .border_1()
        .border_color(tk(idx::BORDER_SUBTLE))
        .cursor_pointer()
        .hover(|s| s.bg(tk(idx::BACKGROUND_SURFACE_HIGHER)))
        .on_click(|_, _, cx| {
            cx.stop_propagation();
            media::close_viewer(cx);
        })
        .child(gpui::svg().path(crate::icons::path("close")).size(z(20.)).text_color(tk(idx::INTERACTIVE_TEXT_DEFAULT)));

    let top_bar = div()
        .id("viewer-top")
        .relative()
        .h(z(40.))
        .flex_none()
        .flex()
        .items_center()
        .gap(z(12.))
        .pr(z(52.))
        .children(author)
        .child(div().flex_1())
        .child(actions)
        .child(close);

    Some(
        div()
            .id("image-viewer")
            .absolute()
            .inset_0()
            .bg(gpui::hsla(0., 0., 0., SCRIM_LIGHTBOX))
            .px(z(24.))
            .py(z(36.))
            .flex()
            .flex_col()
            .gap(z(12.))
            .occlude()
            .on_click(|_, _, cx| {
                media::close_viewer(cx);
            })
            .child(match v.video.as_ref() {
                Some(key) => div().absolute().inset_0().flex().items_center().justify_center().child(crate::ui::chat::video_player::viewer_element(key, v.url.clone(), (w, h), v.height > v.width, cx)).into_any_element(),
                None => div().absolute().inset_0().overflow_hidden().child(zoomable_image(v.url.clone(), w, h, cx)).into_any_element(),
            })
            .child(top_bar)
            .into_any_element(),
    )
}

#[cfg(test)]
mod tests {
    use super::clamp_offset;

    #[test]
    fn panning_stops_at_the_image_edges_like_the_client() {
        assert_eq!(clamp_offset((500., 400.), (1000., 800.), (0., 0.), (50., 50.)), (0., 0.));
        assert_eq!(clamp_offset((2000., 400.), (1000., 800.), (0., 0.), (100., 30.)), (100., 0.));
        assert_eq!(clamp_offset((2000., 1600.), (1000., 800.), (450., 0.), (100., -900.)), (500., -400.));
    }
}
