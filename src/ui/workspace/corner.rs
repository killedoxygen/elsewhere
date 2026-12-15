//! Settings and its return action share one fixed target at the shelf foot.
use super::*;

const SIZE: f32 = metric::CONTROL;
const BOTTOM: f32 = shelf::FOOT + (metric::ROW - SIZE) / 2.;
const LEFT: f32 = 24. - SIZE / 2.;
pub(in crate::ui) const CORNER_CLEARANCE: f32 = LEFT + SIZE + 4.;

impl Desktop {
    pub(super) fn settings_corner(&self, cx: &Context<Self>) -> Stateful<Div> {
        let p = self.palette;
        let back = self.settings.is_some();
        let ready = !back && self.app.updates.ready();
        let icon = if back { Icon::ArrowLeft } else { Icon::Sliders };
        let ink = if ready { p.accent } else { p.ink_2 };
        let show_hint = self.menu.is_none() && self.view.dialog.is_none();
        let button = kit::floating_button(p, glyph(icon, ink).size(px(22.)))
            .absolute()
            .bottom(px(BOTTOM))
            .left(px(LEFT))
            .size(px(SIZE))
            .p(px(3.))
            .block_mouse_except_scroll();
        if back {
            let label = self.settings_back_label();
            return button
                .tap("settings-back", cx, Self::settings_back)
                .role(Role::Button)
                .aria_label(label)
                .when(show_hint, |s| s.tooltip(hint(format!("{label}   Esc"), p)));
        }
        button
            .tap("settings", cx, Self::open_settings)
            .role(Role::Button)
            .aria_label("Settings")
            .when(ready, |s| s.aria_description("Update ready"))
            .when(show_hint, |s| {
                let title = if ready {
                    "Settings, update ready"
                } else {
                    "Settings"
                };
                s.tooltip(hint(self.keys(title, ","), p))
            })
    }
}
