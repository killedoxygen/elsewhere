//! Suggestions are for the field under the pointer or keyboard, never a background tab.
use super::*;

impl Desktop {
    pub(in crate::ui) fn complete(&mut self, side: Side) {
        if let Some(mut name) = self.suggestions.as_ref().and_then(|s| s.selected()) {
            name.push(if cfg!(windows) && self.app.pane(side).path.is_local() {
                '\\'
            } else {
                '/'
            });
            self.suggestions = self.app.suggest(side, &name);
            self.view.path_text = name;
            self.view.focus_field = Focus::Take;
        }
    }

    pub(in crate::ui) fn completions(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let Some(Field::Path(side)) = self.editing else {
            return None;
        };
        let choices = self.suggestions.as_ref()?;
        if choices.names().is_empty() {
            return None;
        }
        let p = self.palette;
        let mut list = surface(p)
            .absolute()
            .left(px(self.layout.left_of(side) + 8.))
            .w(px((self.layout.pane(side) - 16.).min(440.)))
            .p(px(4.))
            .occlude();
        let icon = if self.app.pane(side).path.is_local() {
            Icon::LocalFolder
        } else {
            Icon::Folder
        };
        for (i, name) in choices.names().iter().enumerate() {
            list = list.child(
                kit::line(p)
                    .object(icon)
                    .name(name.clone())
                    .selected(i == choices.cursor, true)
                    .into_row()
                    .tap(("complete", i), cx, move |d: &mut Self| {
                        if let Some(s) = &mut d.suggestions {
                            s.cursor = i
                        }
                        d.complete(side);
                    }),
            );
        }
        Some(popover("path-choices", list, true, RAIL + 2.).into_any_element())
    }
}
