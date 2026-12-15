//! The shelf's Settings control floats above empty space. Where files reach
//! the corner it rests in the left margin, clear of the first column.
use super::*;

const SURROUND: f32 = 3.;
const SIZE: f32 = metric::CONTROL;
const BOTTOM: f32 = shelf::FOOT + (metric::ROW - SIZE) / 2.;
const PEEK: f32 = 14.;
const LEFT: f32 = 24. - SIZE / 2.;

impl Desktop {
    fn corner_occupied(&self) -> bool {
        let Some(&(side, rect)) = self
            .layout
            .panes
            .iter()
            .find(|(_, r)| r.x == 0. && r.y + r.height >= self.layout.height)
        else {
            return false;
        };
        let room = rect.height - RAIL - (SIZE + BOTTOM + 4.);
        if let Some(table) = self.app.comparison.table() {
            return metric::CAPTIONS + 38. + table.lines.len() as f32 * metric::ROW > room;
        }
        let tab = self.app.folders.front(side);
        if let Some(search) = self.app.search.as_ref().filter(|s| s.tab == tab.id) {
            return 36. + search.rows.len() as f32 * metric::ROW > room;
        }
        match self.app.stage(tab.id) {
            Stage::Open => {
                let ghosts = self.landing.get(&tab.id).map_or(0, |l| l.ghosts.len());
                metric::CAPTIONS + view::leading_height(&tab.folder, rect.width, ghosts) > room
            }
            Stage::Asking => {
                self.page(side).1 < LEFT + SIZE
                    && self.choices.get(&tab.id).is_some_and(|s| {
                        s.bounds_for_item(s.bottom_item()).is_some_and(|b| {
                            b.bottom() + s.offset().y > px(self.layout.height - BOTTOM - SIZE)
                        })
                    })
            }
            Stage::Lost | Stage::Opening => true,
        }
    }

    pub(super) fn settings_corner(&self, cx: &Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let ready = self.app.updates.ready();
        let ink = if ready { p.accent } else { p.ink_2 };
        let title = if ready {
            "Settings, update ready"
        } else {
            "Settings"
        };
        let open = self.view.settings_hover || !self.corner_occupied();
        // Keep a continuous hit target from the edge to the expanded button.
        // Wheel events still go to the list beneath it.
        div()
            .absolute()
            .bottom(px(BOTTOM))
            .left_0()
            .h(px(SIZE))
            .w(px(if open { LEFT + SIZE } else { PEEK }))
            .block_mouse_except_scroll()
            .child(div().absolute().inset_0().with_spring(
                "settings-float",
                kit::motion::switch(open),
                move |slot, t| {
                    let diameter = PEEK + (SIZE - PEEK) * t;
                    let surround = 2. + (SURROUND - 2.) * t;
                    let face = glyph(Icon::Sliders, ink).size(px(12. + 10. * t));
                    slot.child(
                        kit::floating_button(p, face)
                            .absolute()
                            .left(px(LEFT * t))
                            .top(px((SIZE - diameter) / 2.))
                            .size(px(diameter))
                            .p(px(surround)),
                    )
                },
            ))
            .tap("settings", cx, Desktop::open_settings)
            .on_hover(cx.listener(|d, over: &bool, _, cx| {
                if d.view.settings_hover != *over {
                    d.view.settings_hover = *over;
                    cx.notify();
                }
            }))
            .role(Role::Button)
            .aria_label("Settings")
            .when(ready, |s| s.aria_description("Update ready"))
            .when(self.menu.is_none() && self.view.dialog.is_none(), |s| {
                s.tooltip(hint(self.keys(title, ","), p))
            })
    }
}
