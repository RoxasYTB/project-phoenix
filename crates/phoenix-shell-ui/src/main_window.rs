use gpui::{AnyElement, Context, IntoElement, ParentElement, Pixels, Styled, Window, div, prelude::FluentBuilder};
use phoenix_host::AppHost;

pub struct Regions {
    pub rail: AnyElement,
    pub sidebar: AnyElement,
    pub pane: AnyElement,
}

pub trait ShellHost: AppHost {
    fn shell_immersive(&self, window: &Window) -> bool;
    fn shell_title(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement;
    fn shell_regions(&mut self, cx: &mut Context<Self>) -> Regions;
    fn shell_notice(&mut self, cx: &mut Context<Self>) -> Option<AnyElement>;
    fn shell_panels(&mut self, cx: &mut Context<Self>) -> AnyElement;
}

fn below_notice(el: AnyElement, grow: bool, notice_h: Option<Pixels>) -> AnyElement {
    let Some(h) = notice_h else {
        return el;
    };
    div()
        .when(grow, |d| d.flex_1().min_w_0())
        .when(!grow, |d| d.flex_none())
        .h_full()
        .flex()
        .flex_col()
        .child(div().flex_none().h(h))
        .child(div().flex_1().min_h_0().flex().child(el))
        .into_any_element()
}

pub fn render<H: ShellHost>(host: &mut H, window: &mut Window, cx: &mut Context<H>) -> AnyElement {
    if host.shell_immersive(window) {
        crate::title_bar::record_viewport(window);
        return div().size_full().flex().child(host.shell_regions(cx).pane).into_any_element();
    }
    let title = host.shell_title(window, cx);
    let Regions { rail, sidebar, pane } = host.shell_regions(cx);
    let notice = host.shell_notice(cx);
    let notice_h = notice.is_some().then(|| phoenix_theme::z(phoenix_desktop::streamer::NOTICE_H));
    let sidebar = below_notice(sidebar, false, notice_h);
    let panels = host.shell_panels(cx);
    let pane = below_notice(pane, true, notice_h);
    let left_col = div()
        .flex_none()
        .h_full()
        .flex()
        .flex_col()
        .child(div().flex_1().min_h_0().flex().flex_row().child(rail).child(sidebar))
        .child(panels);
    div()
        .size_full()
        .flex()
        .flex_col()
        .child(title)
        .child(div().flex_1().min_h_0().flex().flex_row().relative().child(left_col).child(pane).children(notice))
        .into_any_element()
}
