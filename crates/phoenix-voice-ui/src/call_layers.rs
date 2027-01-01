use std::cell::Cell;

use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, div, prelude::*};
use phoenix_theme::z;

use crate::call::{set_strip_open, strip_open};
use crate::call_controls::participants_pill;
use crate::call_tile::TileBox;

pub type TileRender<'a, H, T> = &'a dyn Fn(&H, &T, TileBox, &mut Context<H>) -> AnyElement;

#[derive(Clone, Copy)]
pub struct LayerBox {
    pub w: f32,
    pub h: f32,
    pub fade: f32,
}

thread_local! {
    static IN_STRIP: Cell<bool> = const { Cell::new(false) };
}

pub fn in_strip() -> bool {
    IN_STRIP.with(|c| c.get())
}

pub fn grid_layer<H: 'static, T>(app: &H, tiles: &[T], bx: LayerBox, render: TileRender<H, T>, cx: &mut Context<H>) -> AnyElement {
    let LayerBox { w: gw, h: gh, fade } = bx;
    let n = tiles.len();
    let g = crate::layout::grid(n, gw, gh);
    let (tw, th) = (g.tile_w, g.tile_h());
    let spare = g.top - crate::layout::GRID_PAD_Y;
    div()
        .id("call-grid")
        .absolute()
        .top_0()
        .left_0()
        .w(z(gw))
        .h(z(gh))
        .overflow_y_scroll()
        .pt(z(g.top))
        .pb(z(crate::layout::GRID_PAD_Y + spare - 8.))
        .px(z(8.))
        .flex()
        .flex_col()
        .children(tiles.chunks(g.columns.max(1)).enumerate().map(|(r, row)| {
            div().flex_none().flex().justify_center().children(row.iter().enumerate().map(|(c, tile)| {
                let i = r * g.columns + c;
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .when(g.pad_column, |d| d.px(z(2.)))
                    .when(!g.last_column(i, n), |d| d.mr(z(8.)))
                    .when(!g.last_row(i), |d| d.mb(z(8.)))
                    .child(render(app, tile, TileBox { w: tw, h: th, rule_w: tw, fade, toolbar: None }, cx))
            }))
        }))
        .into_any_element()
}

pub fn focused_layer<H: 'static, T>(app: &H, tiles: &[T], fi: usize, aspect: f32, bx: LayerBox, render: TileRender<H, T>, cx: &mut Context<H>) -> AnyElement {
    use crate::layout as cl;
    let LayerBox { w: gw, h: gh, fade } = bx;
    let open = strip_open();
    let rest: Vec<&T> = tiles.iter().enumerate().filter(|(i, _)| *i != fi).map(|(_, t)| t).collect();
    let ft = &tiles[fi];
    let f = cl::focus(gw, gh, aspect, open, rest.len());
    let strip_shown = f.strip.is_some();
    // Only reserve the part of the bottom toolbar that overlaps the video.
    let toolbar = Some((f.y + f.h - (gh - 88.)).max(0.));
    let main = TileBox { w: f.w, h: f.h, rule_w: gw, fade, toolbar };
    div()
        .absolute()
        .top_0()
        .left_0()
        .w(z(gw))
        .h(z(gh))
        .child(div().absolute().left(z(f.x)).top(z(f.y)).child(render(app, ft, main, cx)))
        .children(f.strip.map(|s| {
            IN_STRIP.with(|c| c.set(true));
            let strip = div()
                .absolute()
                .left(z(cl::STRIP_GAP))
                .right(z(cl::STRIP_GAP))
                .top(z(s.top))
                .h(z(cl::STRIP_TILE_H))
                .flex()
                .justify_center()
                .children(rest.iter().take(s.count).enumerate().map(|(i, tile)| {
                    div()
                        .flex_none()
                        .when(i > 0, |d| d.ml(z(cl::STRIP_GAP)))
                        .child(render(app, tile, TileBox { w: s.tile_w, h: cl::STRIP_TILE_H, rule_w: s.rule_w, fade, toolbar: None }, cx))
                }));
            IN_STRIP.with(|c| c.set(false));
            strip
        }))
        .child(strip_button(open && strip_shown, f.action_top, fade, cx))
        .into_any_element()
}

fn strip_button<H: 'static>(open: bool, top: f32, fade: f32, cx: &mut Context<H>) -> impl IntoElement + use<H> {
    div().absolute().left_0().right_0().top(z(top)).flex().justify_center().opacity(fade).child(participants_pill(open).on_click(cx.listener(|_: &mut H, _, _, cx| {
        set_strip_open(!strip_open());
        cx.notify();
    })))
}
