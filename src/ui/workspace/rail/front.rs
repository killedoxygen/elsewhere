//! A tab identifies its location. The full address is available to edit or copy,
//! and its parents are resolved on demand in the path menu.
use super::*;

const START: f32 = 6.;
const ICON: f32 = 24. + 6.;
const NAME_GAP: f32 = 10.;
const MENU: f32 = FACE;
const LOCAL_LIMIT: f32 = 204.;
const REMOTE_LIMIT: f32 = 244.;

pub(super) struct Front {
    icon: Icon,
    name: SharedString,
    name_width: f32,
    leaf: Option<SharedString>,
    leaf_width: f32,
    listing: bool,
}

impl Front {
    pub fn width(&self) -> f32 {
        let path = if self.listing { MENU } else { 0. };
        let secondary = if self.leaf.is_some() {
            NAME_GAP + self.leaf_width
        } else {
            0.
        };
        let limit = if self.icon == Icon::Laptop {
            LOCAL_LIMIT
        } else {
            REMOTE_LIMIT
        };
        (START + ICON + self.name_width + secondary + path).min(limit) + FACE
    }
}

/// A folded corner carries the local paper or remote coral from the file
/// icons. The glyph conveys the same distinction without depending on colour.
fn mark(icon: Icon, local: bool, p: Palette) -> Div {
    let (paper, ink) = if local {
        (p.here, p.on_here)
    } else {
        (mix(p.there, p.accent, 0.45), p.on_there)
    };
    kit::folder_mark(icon, paper, ink)
}

/// Keep the entire end of the tab clickable. Only the inset circle lights up.
fn end_button(icon: Icon, tone: Tone) -> Div {
    row()
        .size(px(FACE))
        .flex_none()
        .justify_center()
        .group("tab-end")
        .child(
            row()
                .size(px(FACE - 8.))
                .justify_center()
                .rounded_full()
                .group_hover("tab-end", move |s| s.bg(mix(tone.fill, tone.ink, 0.12)))
                .child(glyph(icon, mix(tone.ink, tone.fill, 0.2)).size(px(19.))),
        )
}

/// Keep the host identifiable even when both names are long. A very short
/// secondary label leaves all its unused space to the host, and vice versa.
fn split(width: f32, name: f32, leaf: f32) -> (f32, f32, f32) {
    // Tighten the gap before abbreviating either name in a compact pane.
    let gap = (width - name - leaf).clamp(6., NAME_GAP);
    let available = (width - gap).max(0.);
    if leaf == 0. || available < name.min(36.) + leaf.min(36.) {
        return (width, 0., 0.);
    }
    let first = (available * 0.52).round().min(name).max(available - leaf);
    (first, gap, available - first)
}

pub(super) fn folder_name(tab: &Tab) -> String {
    let pane = &tab.folder;
    if pane.path == pane.home {
        "Home".to_owned()
    } else if matches!(&pane.path, Location::Remote(path) if path == "/")
        || matches!(&pane.path, Location::Local(path) if path == std::path::Path::new("/"))
    {
        "Root".to_owned()
    } else {
        pane.path.leaf()
    }
}

impl Desktop {
    pub(super) fn close_button(&self, id: TabId, tone: Tone, cx: &Context<Self>) -> Stateful<Div> {
        let tab = self.app.folders.tab(id).expect("a visible tab");
        let label = if tab.place == Place::Asking {
            "Close tab".to_owned()
        } else {
            format!("Close tab, {}", self.tab_name(tab))
        };
        end_button(Icon::Close, tone)
            .action(("close-tab", id), cx, Action::CloseTab(id))
            .button_label(label)
            .when(self.menu.is_none(), |button| {
                let hint = if id == self.app.folders.front(self.shown()).id {
                    self.keys("Close tab", Cmd::Close)
                } else {
                    "Close tab".to_owned()
                };
                button.hint(hint, self.palette)
            })
    }

    pub(super) fn front(&self, tab: &Tab, listing: bool) -> Front {
        let pane = &tab.folder;
        let (icon, name, leaf) = match &tab.place {
            Place::Here => (Icon::Laptop, self.tab_name(tab), None),
            Place::Asking => (Icon::Host, self.tab_name(tab), None),
            Place::Host(host) => {
                let (icon, name) = self.device(host);
                (
                    icon,
                    name,
                    (pane.path != pane.home).then(|| folder_name(tab)),
                )
            }
        };
        Front {
            icon,
            listing,
            name_width: self.wide(&name, STRONG),
            leaf_width: leaf.as_ref().map_or(0., |s| self.wide(s, PLAIN)),
            name: name.into(),
            leaf: leaf.map(Into::into),
        }
    }

    pub(super) fn tab_path(
        &self,
        tab: Div,
        side: PaneId,
        face: Front,
        width: f32,
        tone: Tone,
        cx: &Context<Self>,
    ) -> Div {
        let p = self.palette;
        let front = self.app.folders.front(side);
        let id = front.id;
        let path = front.folder.path.label();
        // Keep the close target intact as the label, mark and path menu yield.
        let width = (width - FACE).max(0.);
        // The connection title can open its own menu when window controls
        // squeeze out the icon. A folder still needs its separate path menu.
        let minimum = START
            + if face.listing {
                face.name_width.min(24.)
            } else {
                face.name_width
            };
        let show_menu = face.listing && width >= minimum + MENU;
        let show_icon = width >= minimum + ICON + if show_menu { MENU } else { 0. };
        let name_space =
            (width - START - if show_icon { ICON } else { 0. } - if show_menu { MENU } else { 0. })
                .max(0.);
        let (first, gap, last) = split(name_space, face.name_width, face.leaf_width);
        let mut tab = tab.pl(px(START)).overflow_hidden();
        if show_icon {
            let handle =
                row()
                    .w(px(ICON))
                    .h(px(28.))
                    .flex_none()
                    .child(mark(face.icon, front.is_here(), p));
            let what = front.host().unwrap_or(if front.is_here() {
                "This computer"
            } else {
                "Connection"
            });
            tab = tab.child(
                self.menu_button(handle, ("tab", id), Menu::Tab(id), cx)
                    .button_label("Tab options")
                    .context_menu(Menu::Past(side), cx)
                    .when(self.menu.is_none(), |button| {
                        button.hint(what.to_owned(), p)
                    }),
            );
        }
        let name = row()
            .w(px(name_space))
            .flex_none()
            .h(px(28.))
            .child(
                label(face.name.clone())
                    .font_weight(STRONG)
                    .w(px(first))
                    .flex_none(),
            )
            .when_some(face.leaf.filter(|_| last > 0.), |r, leaf| {
                r.child(
                    label(leaf)
                        .w(px(last))
                        .flex_none()
                        .ml(px(gap))
                        .text_color(mix(tone.ink, tone.fill, 0.24)),
                )
            });
        if !face.listing {
            return tab
                .child(
                    self.menu_button(name, ("connection-tab", id), Menu::Tab(id), cx)
                        .button_label("New tab options")
                        .when(self.menu.is_none(), |button| button.hint(face.name, p)),
                )
                .child(self.close_button(id, tone, cx));
        }
        let tooltip = front
            .host()
            .map_or_else(|| path.clone(), |host| format!("{host}  {path}"));
        let title = name
            .tap(("address", id), cx, move |d: &mut Self| d.open_path(side))
            .button_label(format!("Edit path {tooltip}"))
            .when(self.menu.is_none(), |button| button.hint(tooltip, p))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |d, e: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    d.open_beside(side, e.position);
                    cx.notify()
                }),
            );
        tab = tab.child(title);
        if show_menu {
            let menu = end_button(Icon::ChevronDown, tone);
            tab = tab.child(
                self.menu_button(menu, ("ancestors", id), Menu::Ancestors(side), cx)
                    .button_label("Show path and enclosing folders")
                    .when(self.menu.is_none(), |button| {
                        button.hint("Show path and enclosing folders", p)
                    }),
            );
        }
        tab.child(self.close_button(id, tone, cx))
    }

    pub(super) fn tab_field(
        &self,
        tab: Div,
        side: PaneId,
        field: RailField,
        width: f32,
        tone: Tone,
        cx: &Context<Self>,
    ) -> Div {
        let icon = match field {
            RailField::Filter => Icon::Search,
            RailField::Path => Icon::GoTo,
        };
        let editor = self.editor(
            Field::Rail(side, field),
            &self.view.rail_input.text,
            field.hint(),
        );
        tab.pl(px(10.))
            .gap(px(4.))
            .overflow_hidden()
            .when(width >= 120., |t| t.child(glyph(icon, tone.ink)))
            .child(Reveal::Hint.show(("tab-editor", side.0), editor.text_color(tone.ink)))
            .child(
                end_button(Icon::Close, tone)
                    .tap(("close-field", side.0), cx, move |d: &mut Self| {
                        if d.view.rail == Some((side, RailField::Filter)) {
                            d.clear_filter(side)
                        }
                        d.view.rail = None
                    })
                    .button_label("Close field"),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{NAME_GAP, split};
    #[test]
    fn both_labels_share_available_space() {
        for width in 0..400 {
            for name in [12., 40., 64., 1500.] {
                for leaf in [0., 20., 32., 1200.] {
                    let (a, gap, b) = split(width as f32, name, leaf);
                    assert!(a >= 0. && b >= 0.);
                    assert_eq!(a + gap + b, width as f32);
                    assert!(gap <= NAME_GAP);
                    if leaf > 0. && width as f32 >= name + leaf + 6. {
                        assert!(a >= name && b >= leaf);
                    }
                }
            }
        }
    }
}
