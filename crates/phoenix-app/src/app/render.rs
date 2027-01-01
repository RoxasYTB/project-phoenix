use super::*;

impl Focusable for PhoenixApp {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for PhoenixApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        phoenix_shell_ui::frame::sync(self, window, cx);
        self.sync_referer_route();
        let body = self.root_body(window, cx);
        let body = phoenix_shell_ui::layout::shaken(body, ui::shake::offset(window, crate::ui::settings::effects::reduced_motion()));
        let boot = ui::boot::render(self, window, cx);
        let root = div()
            .id("phoenix-root")
            .when(ui::a11y::on(), |d| d.role(gpui::Role::Application).aria_label("Discord"));
        let root = self
            .wire_root(root, window, cx)
            .size_full()
            .relative()
            .map(crate::fonts::ui_root)
            .text_color(c(Palette::TEXT_NORMAL))
            .bg(c(Palette::BG_TERTIARY))
            .child(crate::ui::chat::video_player::frame_probe().absolute().size_0())
            .children(crate::theme::client_theme::backdrop(window))
            .child({
                let (dx, dy) = ui::easter::shake_offset(window);
                ui::popout_motion::base(div().size_full().relative().left(gpui::px(dx)).top(gpui::px(dy)).child(body))
            })
            .children(self.root_layers(boot, window, cx));
        crate::media::lru::scope(root)
    }
}

thread_local! {
    static REFERER_ROUTE: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

pub(crate) fn referer_route(guild: Option<Id>, channel: Option<Id>) -> String {
    match (guild, channel) {
        (Some(g), Some(c)) => format!("/channels/{}/{}", g.0, c.0),
        (None, Some(c)) => format!("/channels/@me/{}", c.0),
        (Some(g), None) => format!("/channels/{}", g.0),
        (None, None) => "/channels/@me".to_owned(),
    }
}

impl PhoenixApp {
    fn sync_referer_route(&self) {
        let route = referer_route(self.sel.guild, self.sel.channel);
        REFERER_ROUTE.with(|last| {
            if *last.borrow() != route {
                self.backend.set_route(&route);
                *last.borrow_mut() = route;
            }
        });
    }
}

#[cfg(test)]
mod referer_tests {
    use super::*;

    #[test]
    fn routes_match_the_client_paths() {
        assert_eq!(referer_route(None, None), "/channels/@me");
        assert_eq!(referer_route(None, Some(Id(5))), "/channels/@me/5");
        assert_eq!(referer_route(Some(Id(1)), Some(Id(2))), "/channels/1/2");
        assert_eq!(referer_route(Some(Id(1)), None), "/channels/1");
    }
}
