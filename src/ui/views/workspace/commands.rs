use super::*;

pub(super) const HEIGHT: f32 = 48.;

impl Desktop {
    pub(super) fn commands(&self, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let l = self.layout;
        let wide = l.width - l.sidebar > 820.;
        let linked = self.app.linked.is_some();
        let tool = |icon, text: &'static str| {
            row()
                .h(px(29.))
                .rounded(px(7.))
                .px(px(7.))
                .gap(px(5.))
                .hover(move |s| s.bg(p.hover_side))
                .child(glyph(icon, p.ink_2).size(px(20.)))
                .when(!l.compact, |r| r.child(detail(text, p.ink_2)))
        };
        let mut bar = row().w_full().h(px(HEIGHT)).flex_none().gap(px(5.));
        if l.sidebar == 0. {
            if l.width >= metric::SIDEBAR_FROM && self.connected() {
                bar = bar.child(
                    control(Icon::Sidebar, p)
                        .tap("show-side", cx, |d| d.app.view.sidebar = Some(true))
                        .tooltip(hint("Show places and hosts", p)),
                );
            }
            bar = bar.child(
                row()
                    .gap(px(6.))
                    .px(px(4.))
                    .child(mark(p))
                    .when(!l.compact || !self.connected(), |r| {
                        r.child(label("Elsewhere").font_weight(STRONG))
                    }),
            );
        }
        bar = bar.child(div().flex_1());
        if self.connected() {
            if self.comparing() {
                bar = bar
                    .child(
                        control(Icon::Close, p)
                            .action("leave-compare", cx, Action::CloseCompare)
                            .tooltip(hint("Close comparison", p)),
                    )
                    .child(detail("Comparing folders", p.ink_2));
            } else {
                let pair = tool(
                    Icon::Bookmark,
                    if linked { "Linked" } else { "Folder pair" },
                )
                .when(linked, |r| r.bg(p.pill))
                .child(glyph(Icon::ChevronDown, p.ink_3).size(px(15.)));
                bar = bar
                    .child(
                        self.menu_button(pair, "pair", Menu::Pair, cx)
                            .tooltip(hint("Save or link these folders", p)),
                    )
                    .child(
                        tool(Icon::Swap, "Compare")
                            .action("compare-folders", cx, Action::Compare)
                            .tooltip(hint("Compare folders", p)),
                    );
            }
        } else if wide && !self.app.connecting() {
            let count = self.app.local.selected.len();
            let text = if count > 0 {
                "You’ll choose when to upload after connecting."
            } else if self.app.view.preferences.welcomed {
                "Choose a recent pair to reopen both folders."
            } else {
                "You can select files on this computer before you connect."
            };
            bar = bar.child(detail(text, p.ink_3));
        }
        bar = bar.child(div().flex_1());
        if l.sidebar == 0. {
            if wide && let Some(activity) = self.activity(true, cx) {
                bar = bar.child(div().max_w(px(184.)).child(activity));
            }
            if l.compact {
                bar = bar.child(self.transfers_button(cx));
            } else {
                bar = bar.child(
                    tool(Icon::Transfers, "Transfers")
                        .when_some(self.badge().filter(|_| !wide), |r, b| r.child(b))
                        .tap("transfers", cx, |d| {
                            d.app.view.transfers = !d.app.view.transfers
                        }),
                );
            }
            bar = bar.child(
                self.menu_button(control(Icon::Sliders, p), "options", Menu::Settings, cx)
                    .tooltip(hint("Settings", p)),
            );
        }
        bar
    }
}
