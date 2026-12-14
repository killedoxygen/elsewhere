//! Permanent navigation and a compact representation of the current view.
use super::*;
use explorer::folder::{Mode, Nav};

impl Desktop {
    pub(super) fn folder_tools(&self, side: Side, cx: &Context<Self>) -> [Piece; 2] {
        let p = self.palette;
        let pane = self.app.pane(side);
        let mode = pane.mode();
        let up = if let Some(parent) = pane.path.parent() {
            let name = if parent == pane.home {
                "Home".into()
            } else {
                parent.leaf()
            };
            control(Icon::Up, p)
                .mb(px(LIFT))
                .action(("up", side as usize), cx, Action::History(side, Nav::Go))
                .role(Role::Button)
                .aria_label("Up one folder")
                .tooltip(hint(format!("Up to {name} (Alt ↑)"), p))
                .into_any_element()
        } else {
            // Reserve the same space at the filesystem root.
            row()
                .justify_center()
                .child(glyph(Icon::Up, p.ink_3))
                .size(px(metric::CONTROL))
                .mb(px(LIFT))
                .flex_none()
                .opacity(0.35)
                .into_any_element()
        };
        let view = self
            .menu_button(
                kit::control_face(layout_glyph(mode, p.ink_2), p),
                ("view", side as usize),
                Menu::View(side),
                cx,
            )
            .mb(px(LIFT))
            .role(Role::Button)
            .aria_label(format!("View, {}", mode.label()))
            .when(self.menu.is_none(), |button| {
                button.tooltip(hint(format!("Change view ({})", mode.label()), p))
            });
        [
            Piece::new(metric::CONTROL, up),
            Piece::new(metric::CONTROL, view).spare(),
        ]
    }
}

/// A 14px drawing in the same 28px hit area in every mode.
fn layout_glyph(mode: Mode, ink: Rgba) -> Div {
    let bar = |w, h| div().w(px(w)).h(px(h)).rounded(px(1.)).bg(ink);
    match mode {
        Mode::List | Mode::Tree => col().gap(px(3.)).items_end().children((0..3).map(|i| {
            let inset = if mode == Mode::Tree {
                i as f32 * 3.
            } else {
                0.
            };
            row()
                .gap(px(2.))
                .child(bar(2., 2.))
                .child(bar(10. - inset, 2.))
        })),
        Mode::Icons => col()
            .gap(px(2.))
            .children((0..2).map(|_| row().gap(px(2.)).child(bar(6., 6.)).child(bar(6., 6.)))),
        Mode::Columns => row().gap(px(2.)).children((0..3).map(|_| bar(3., 13.))),
    }
}
