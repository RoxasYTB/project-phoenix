use super::*;
use phoenix_shell_ui::main_window::{Regions, ShellHost};

impl ShellHost for PhoenixApp {
    fn shell_immersive(&self, window: &Window) -> bool {
        ui::call_view::immersive(self, window)
    }

    fn shell_title(&mut self, window: &mut Window, cx: &mut Context<Self>) -> gpui::AnyElement {
        match self.regions.as_ref() {
            Some(r) => {
                ui::title_bar::record_viewport(window);
                r.title()
            }
            None => ui::title_bar::render(self, window, cx).into_any_element(),
        }
    }

    fn shell_regions(&mut self, cx: &mut Context<Self>) -> Regions {
        let regions = self.regions.get_or_insert_with(|| ui::region::Regions::new(cx));
        Regions { rail: regions.rail(), sidebar: regions.sidebar(), pane: regions.pane() }
    }

    fn shell_notice(&mut self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        ui::test_mode::pump(self, cx);
        crate::demo_account::notice(self, cx)
            .or_else(|| ui::join_flow::lurker_banner(self, cx))
            .or_else(|| ui::voice_elsewhere::notice(self, cx))
            .or_else(|| ui::no_input::notice(self, cx))
            .or_else(|| crate::streamer::notice(self, cx))
            .or_else(|| ui::view_as::notice(self, cx))
            .or_else(|| ui::test_mode::notice(self, cx))
    }

    fn shell_panels(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        match self.regions.as_ref() {
            Some(r) => r.panels(),
            None => ui::sidebar::panels(self, cx).into_any_element(),
        }
    }
}
