//! A fixed-size shortcut aligned with Settings on the expanded shelf.
use super::*;

const SIZE: f32 = metric::CONTROL;
const BOTTOM: f32 = shelf::FOOT + (metric::ROW - SIZE) / 2.;
const LEFT: f32 = 24. - SIZE / 2.;

impl Desktop {
    pub(super) fn settings_corner(&self, cx: &Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let ready = self.app.updates.ready();
        let ink = if ready { p.accent } else { p.ink_2 };
        let title = if ready {
            "Settings, update ready"
        } else {
            "Settings"
        };
        kit::floating_button(p, glyph(Icon::Sliders, ink).size(px(22.)))
            .absolute()
            .bottom(px(BOTTOM))
            .left(px(LEFT))
            .size(px(SIZE))
            .p(px(3.))
            .block_mouse_except_scroll()
            .tap("settings", cx, Desktop::open_settings)
            .role(Role::Button)
            .aria_label("Settings")
            .when(ready, |s| s.aria_description("Update ready"))
            .when(self.menu.is_none() && self.view.dialog.is_none(), |s| {
                s.tooltip(hint(self.keys(title, ","), p))
            })
    }
}
