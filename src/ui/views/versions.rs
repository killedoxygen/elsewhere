use super::*;
use crate::files::Entry;

impl Desktop {
    pub(super) fn versions(&self, entries: &[Entry; 2], active: Side, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let compact = self.layout.width < 760.;
        let mut tabs = row().gap(px(4.));
        let mut panes = row().items_start().gap(px(16.)).min_h_0();
        for (side, title) in [(Side::Local, "Local"), (Side::Remote, "Remote")] {
            let item = &entries[side as usize];
            if compact {
                tabs = tabs.child(
                    button(title, p)
                        .when(active == side, |tab| tab.bg(p.pill))
                        .tap(("version", side as usize), cx, move |d| {
                            if let Some(Dialog::Versions(_, selected)) = &mut d.app.view.dialog {
                                *selected = side;
                            }
                        }),
                );
                if side != active {
                    continue;
                }
            }
            let Ok(node) = self.app.node(side).child(&item.name) else {
                continue;
            };
            let header = row()
                .gap(px(10.))
                .when(!compact, |r| r.child(label(title).font_weight(STRONG)))
                .child(detail(format::bytes(item.size), p.ink_2))
                .child(detail(format::date(item.modified), p.ink_2));
            // Each preview has its own scroll position and editor action.
            panes = panes.child(
                col()
                    .id(("version-preview", side as usize))
                    .gap(px(10.))
                    .flex_1()
                    .child(header)
                    .child(self.preview(side, node, cx)),
            );
        }
        col()
            .gap(px(8.))
            .when(compact, |c| c.child(tabs))
            .child(panes)
    }
}
