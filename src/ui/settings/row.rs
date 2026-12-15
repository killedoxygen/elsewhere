//! One preference, with a trailing control at the same edge in every section.
use super::*;
use kit::radius;

impl Desktop {
    pub(super) fn preference(
        &self,
        item: &Item,
        page: &Page,
        width: f32,
        cx: &Context<Self>,
    ) -> Div {
        let p = self.palette;
        let name = item.command_name();
        let focused = page.selected(name);
        let mut words = col().gap(px(2.)).child(div().child(item.name));
        if !item.note.is_empty() {
            words = words.child(
                div()
                    .text_size(px(12.))
                    .line_height(px(17.))
                    .text_color(p.ink_2)
                    .child(item.note.to_string()),
            );
        }
        let mut outer = row()
            .min_h(px(34.))
            .rounded(px(radius::CONTROL))
            .px(px(ROW_INSET))
            .py(px(6.))
            .gap(px(10.));
        let (control, action, checked) = match item.control {
            Control::Check(on, run) => (tick(on, false, p), Command::Run(run), Some(on)),
            Control::Edit(value) => {
                let text = value.display(&self.app);
                let face = row()
                    .gap(px(6.))
                    .max_w(px(width * 0.55))
                    .justify_end()
                    .child(label(text).text_color(p.ink_2))
                    .child(glyph(Icon::Rename, p.ink_3).size(px(17.)).flex_none());
                (face, Command::Edit(value), None)
            }
            Control::Button(verb, run) => (kit::secondary(verb, p), Command::Run(run), None),
            Control::Status => {
                return outer.child(
                    words
                        .id("update-status-message")
                        .role(Role::Status)
                        .aria_label(item.note.to_string()),
                );
            }
            Control::Themes => unreachable!(),
        };
        let stack = matches!(item.control, Control::Button(verb, _) if self.wide(verb, STRONG) > width * 0.36);
        if stack {
            outer = outer.flex_col().items_start().child(words);
        } else {
            outer = outer.child(words.flex_1());
        }
        let line = outer
            .child(control.flex_none())
            .when(focused, |s| s.bg(p.pill))
            .when(!focused, |s| s.hover(move |s| s.bg(p.hover)))
            .tap(name, cx, move |d: &mut Self| d.click_setting(action))
            .role(if checked.is_some() {
                Role::CheckBox
            } else {
                Role::Button
            })
            .aria_label(name)
            .aria_description(item.note.to_string())
            .when_some(checked, |s, on| {
                s.aria_toggled(if on { Toggled::True } else { Toggled::False })
            })
            .when(focused, |s| s.aria_active_descendant());
        col().child(line)
    }
}
