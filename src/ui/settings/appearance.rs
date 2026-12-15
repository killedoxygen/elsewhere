//! Miniature local and remote panes, painted with the same inks as the
//! workspace. System shows one of each so it remains distinct in either mode.
use super::*;

fn pane(p: Palette, remote: bool) -> Div {
    let fill = |ink, w, h| div().flex_none().w(px(w)).h(px(h)).rounded(px(1.5)).bg(ink);
    let mark = if remote { p.there } else { p.here };
    let folder = if remote { rgb(0xf48a7f) } else { rgb(0xbfb8a4) };
    let muted = kit::mix(p.surface, p.ink, 0.30);
    let line = |color, length| {
        row()
            .gap(px(3.))
            .child(fill(color, 6., 5.))
            .child(fill(muted, length, 2.))
    };
    col()
        .flex_1()
        .h_full()
        .bg(kit::mix(
            p.surface,
            p.ink,
            if p.dark { 0.06 } else { 0.035 },
        ))
        .when(remote, |s| s.rounded_tr(px(5.)).rounded_br(px(5.)))
        .when(!remote, |s| s.rounded_tl(px(5.)).rounded_bl(px(5.)))
        .child(
            row().h(px(14.)).pl(px(4.)).child(
                row()
                    .h(px(9.))
                    .w(px(25.))
                    .pl(px(2.))
                    .gap(px(3.))
                    .bg(p.pill)
                    .rounded(px(4.))
                    .child(fill(mark, 6., 5.))
                    .child(fill(muted, 10., 2.)),
            ),
        )
        .child(
            col()
                .pt(px(4.))
                .pl(px(6.))
                .gap(px(4.))
                .child(line(folder, if remote { 15. } else { 18. }))
                .child(line(folder, if remote { 20. } else { 12. }))
                .child(line(muted, 16.)),
        )
}

impl Desktop {
    pub(super) fn themes(&self, page: &Page, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let mut options = row().gap(px(14.)).px(px(6.)).pt(px(2.)).pb(px(5.));
        for (name, mode) in THEMES {
            let on = self.app.preferences.dark == mode;
            let focused = page.selected(name);
            let left = Palette::of(mode.unwrap_or(false));
            let right = Palette::of(mode.unwrap_or(true));
            let frame = row()
                .w_full()
                .h(px(56.))
                .p(px(2.))
                .rounded(px(9.))
                .border(px(1.5))
                .border_color(if on { p.accent } else { p.surface })
                .when(!on, |s| s.hover(move |s| s.border_color(p.ink_3)))
                .child(
                    row()
                        .size_full()
                        .overflow_hidden()
                        .rounded(px(5.))
                        .child(pane(left, false))
                        .child(pane(right, true)),
                );
            let option = col()
                .w(px(98.))
                .gap(px(3.))
                .items_center()
                .child(frame)
                .child(
                    row()
                        .h(px(22.))
                        .gap(px(3.))
                        .px(px(6.))
                        .rounded(px(6.))
                        .when(focused, |s| s.bg(p.pill))
                        .when(on, |s| s.child(glyph(Icon::Check, p.accent).size(px(16.))))
                        .child(
                            detail(name, if on { p.ink } else { p.ink_2 })
                                .when(on, |s| s.font_weight(STRONG)),
                        ),
                )
                .tap(name, cx, move |d: &mut Self| {
                    d.click_setting(Command::Theme(mode))
                })
                .role(Role::RadioButton)
                .aria_label(name)
                .aria_toggled(if on { Toggled::True } else { Toggled::False })
                .when(focused, |s| s.aria_active_descendant());
            options = options.child(option);
        }
        options
    }
}
