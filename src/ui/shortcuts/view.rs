//! The keyboard stays in the same place. The space below it is either
//! a reference list, one recording, or one practice question.
use super::*;
use kit::{radius, secondary};
mod strip;

fn keycaps(keys: &str, selected: bool, p: Palette) -> Div {
    row()
        .flex_none()
        .gap(px(4.))
        .children(display(keys).split_whitespace().map(|name| {
            kit::cap(name.to_owned(), p)
                .min_w(px(22.))
                .h(px(21.))
                .bg(if selected { p.there } else { p.pill })
                .text_color(if selected { p.on_there } else { p.ink_2 })
                .font_weight(STRONG)
        }))
}

impl Desktop {
    pub(in crate::ui) fn shortcuts_page(
        &self,
        b: &Browser,
        width: f32,
        inset: f32,
        cx: &Context<Self>,
    ) -> Div {
        let p = self.palette;
        let short = self.layout.height < 590.;
        let small = width < 415.;
        let (title, action, key) = match &b.mode {
            Mode::Browse => ("Keyboard shortcuts", "Practice", "P"),
            Mode::Practice(_) => ("Practice", "End practice", "Esc"),
            Mode::Record(_) => ("Change shortcut", "Cancel", "Esc"),
        };
        let header = row()
            .h(px(if short || small { 54. } else { 76. }))
            .flex_none()
            .w_full()
            .justify_between()
            .child(
                word(title)
                    .font_weight(STRONG)
                    .text_size(px(if small { 17. } else { 23. }))
                    .line_height(px(30.))
                    .id("keys-title")
                    .role(Role::Heading)
                    .aria_level(1)
                    .aria_label(title),
            )
            .child(
                secondary(action, p)
                    .when(!small, |s| s.gap(px(8.)).child(kit::cap(key, p)))
                    .tap("practice", cx, |d| {
                        let b = d.browser();
                        if matches!(b.mode, Mode::Browse) {
                            b.practice();
                        } else {
                            b.browse();
                        }
                    })
                    .role(Role::Button)
                    .aria_label(action),
            );
        let keys = match &b.mode {
            Mode::Browse => self.app.preferences.shortcuts.keys(b.selected()),
            Mode::Practice(r) => r
                .correct
                .or_else(|| r.target().filter(|_| r.hint))
                .map_or(b.held.as_str(), |c| self.app.preferences.shortcuts.keys(c)),
            Mode::Record(candidate) => candidate.as_deref().unwrap_or(&b.held),
        };
        let board = board::keyboard(
            width.min(self.layout.height.round()),
            keys,
            p,
            matches!(b.mode, Mode::Record(_)).then_some(cx),
        );
        let gap = if short { 16. } else { 26. };
        let page = col()
            .flex_1()
            .ml(px(inset))
            .w(px(width))
            .items_center()
            .child(header)
            .child(board.mb(px(gap)));
        match &b.mode {
            Mode::Browse => page
                .child(b.groups(width, cx, p).mb(px(8.)))
                .child(self.shortcut_rows(b, short, cx)),
            Mode::Record(candidate) => page.child(self.recording(b, candidate.as_deref(), cx)),
            Mode::Practice(round) => page.child(self.practice_prompt(b, round, cx)),
        }
    }

    fn shortcut_rows(&self, b: &Browser, short: bool, cx: &Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let bindings = &self.app.preferences.shortcuts;
        let group = b.group;
        let mut list = div()
            .id("shortcuts-list")
            .track_scroll(&b.scroll)
            .overflow_y_scroll()
            .min_h_0()
            .flex_1()
            .w_full()
            .mb(px(if short { 6. } else { 12. }));
        for (i, &cmd) in b.commands().iter().enumerate() {
            let selected = i == b.index;
            let keys = bindings.keys(cmd);
            let fixed = cmd.fixed();
            let binding = row()
                .flex_none()
                .h(px(28.))
                .gap(px(7.))
                .child(keycaps(keys, selected, p))
                .child(div().size(px(16.)).when(
                    fixed.is_none() && (selected || keys != cmd.default_keys()),
                    |s| s.child(glyph(Icon::Rename, p.ink_2).size(px(16.))),
                ))
                .id(("binding", i))
                .tooltip(hint(fixed.unwrap_or("Change shortcut"), p))
                .when(fixed.is_none(), |s| {
                    s.cursor_pointer().on_click(cx.listener(move |d, _, _, cx| {
                        cx.stop_propagation();
                        d.browser().choose(group, i);
                        d.browser().record();
                        cx.notify();
                    }))
                });
            list = list.child(
                row()
                    .w_full()
                    .min_h(px(if short { 32. } else { 36. }))
                    .py(px(2.))
                    .px(px(9.))
                    .gap(px(6.))
                    .rounded(px(radius::CONTROL))
                    .when(selected, |s| s.bg(p.hover))
                    .child(div().flex_1().min_w_0().child(cmd.title()))
                    .child(binding)
                    .hover(move |s| s.bg(p.hover))
                    .tap(("shortcut", i), cx, move |d| d.browser().choose(group, i))
                    .role(Role::Button)
                    .aria_selected(selected)
                    .aria_label(format!("{}   {}", cmd.title(), display(keys))),
            );
        }
        list
    }
}

impl Browser {
    fn groups(&self, width: f32, cx: &Context<Desktop>, p: Palette) -> Div {
        let current = self.group;
        let mut tabs = row().w_full().h(px(28.)).gap(px(2.)).flex_none();
        if width < 408. {
            for (icon, index) in [
                (Icon::Back, (current + GROUPS.len() - 1) % GROUPS.len()),
                (Icon::Forward, (current + 1) % GROUPS.len()),
            ] {
                tabs = tabs.child(
                    control(icon, p)
                        .tap(("step-group", index), cx, move |d| {
                            d.browser().change_group(index)
                        })
                        .role(Role::Button)
                        .aria_label(GROUPS[index].title),
                );
                if icon == Icon::Back {
                    tabs = tabs.child(
                        row()
                            .flex_1()
                            .justify_center()
                            .child(word(GROUPS[current].title).font_weight(STRONG)),
                    );
                }
            }
            return tabs;
        }
        tabs = tabs.justify_between();
        for (i, group) in GROUPS.iter().enumerate() {
            let on = i == current;
            tabs = tabs.child(
                button(group.title, p)
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(if on { p.ink } else { p.ink_2 })
                    .when(on, |s| s.bg(p.pill))
                    .tap(("shortcut-group", i), cx, move |d| {
                        d.browser().change_group(i)
                    })
                    .role(Role::Button)
                    .aria_label(group.title)
                    .aria_selected(on),
            );
        }
        tabs
    }
}
