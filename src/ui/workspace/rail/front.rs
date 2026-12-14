//! A tab identifies its location. The full address is available to edit or copy,
//! and its parents are resolved on demand in the path menu.
use super::*;

const START: f32 = 6.;
const ICON: f32 = 24. + 6.;
const NAME_GAP: f32 = 10.;
const MENU: f32 = 25.;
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
        let path = if self.listing { MENU } else { 13. };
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
        (START + ICON + self.name_width + secondary + path).min(limit)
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
    div()
        .relative()
        .flex_none()
        .w(px(23.))
        .h(px(19.))
        .child(
            div()
                .absolute()
                .left(px(1.))
                .top_0()
                .w(px(10.))
                .h(px(7.))
                .rounded_t(px(3.))
                .bg(mix(paper, ink, 0.24)),
        )
        .child(
            row()
                .absolute()
                .inset_0()
                .top(px(2.))
                .rounded(px(kit::radius::MARK))
                .justify_center()
                .bg(paper)
                .child(glyph(icon, ink).size(px(19.))),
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
    pub(super) fn front(&self, tab: &Tab, listing: bool) -> Front {
        let pane = &tab.folder;
        let name = folder_name(tab);
        let (icon, name, leaf) = match &tab.place {
            Place::Here => (Icon::Laptop, name, None),
            Place::Asking => (
                Icon::Host,
                self.app
                    .opening(tab.id)
                    .unwrap_or("New connection")
                    .to_owned(),
                None,
            ),
            Place::Host(host) => {
                let icon = if self.app.book.production_site(host).is_some() {
                    Icon::Warning
                } else if self.app.catalog.entry(host).is_some_and(|e| e.tailnet)
                    || crate::model::catalog::tailnet_name(host).is_some()
                {
                    Icon::Devices
                } else {
                    Icon::Host
                };
                (
                    icon,
                    words::paths::host_label(&self.app.book, host),
                    (listing && pane.path != pane.home).then_some(name),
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
        let minimum = START + face.name_width.min(24.);
        let show_menu = face.listing && width >= minimum + MENU;
        let show_icon = width >= minimum + ICON + if show_menu { MENU } else { 5. };
        let name_space =
            (width - START - if show_icon { ICON } else { 0. } - if show_menu { MENU } else { 5. })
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
                    .role(Role::Button)
                    .aria_label("Tab options")
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |d, e: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            d.open_menu(Menu::Past(side), e.position);
                            cx.notify()
                        }),
                    )
                    .when(self.menu.is_none(), |button| {
                        button.tooltip(hint(what.to_owned(), p))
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
            return tab.child(
                self.menu_button(name, ("connection-tab", id), Menu::Tab(id), cx)
                    .when(self.menu.is_none(), |button| {
                        button.tooltip(hint(face.name, p))
                    }),
            );
        }
        let tooltip = front
            .host()
            .map_or_else(|| path.clone(), |host| format!("{host}  {path}"));
        let title = name
            .tap(("address", id), cx, move |d: &mut Self| d.open_path(side))
            .role(Role::Button)
            .aria_label(format!("Edit path {tooltip}"))
            .when(self.menu.is_none(), |button| {
                button.tooltip(hint(tooltip, p))
            })
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |d, e: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    let pane = d.app.pane(side);
                    let last = words::crumbs::trail(&pane.path, &pane.home)
                        .len()
                        .saturating_sub(1);
                    d.open_beside(side, last, e.position);
                    cx.notify()
                }),
            );
        tab = tab.child(title);
        if show_menu {
            let menu = row()
                .w(px(MENU))
                .h(px(26.))
                .justify_center()
                .flex_none()
                .rounded(px(5.))
                .hover(move |s| s.bg(mix(tone.fill, tone.ink, 0.12)))
                .child(glyph(Icon::ChevronDown, mix(tone.ink, tone.fill, 0.2)).size(px(19.)));
            tab = tab.child(
                self.menu_button(menu, ("ancestors", id), Menu::Ancestors(side), cx)
                    .role(Role::Button)
                    .aria_label("Show path and enclosing folders")
                    .when(self.menu.is_none(), |button| {
                        button.tooltip(hint("Show path and enclosing folders", p))
                    }),
            );
        }
        tab
    }

    pub(super) fn tab_field(
        &self,
        tab: Div,
        side: PaneId,
        width: f32,
        tone: Tone,
        cx: &Context<Self>,
    ) -> Div {
        let (icon, field, value, hint) = if self.view.filter == Some(side) {
            (
                Icon::Search,
                Field::Filter(side),
                &self.view.filter_text,
                "Filter this folder",
            )
        } else {
            (
                Icon::GoTo,
                Field::Path(side),
                &self.view.path_text,
                "Path or ~/folder",
            )
        };
        let quiet = mix(tone.ink, tone.fill, 0.2);
        tab.pl(px(10.))
            .pr(px(3.))
            .gap(px(4.))
            .overflow_hidden()
            .when(width >= 120., |t| t.child(glyph(icon, tone.ink)))
            .child(Reveal::Hint.show(
                ("tab-editor", side.0),
                self.editor(field, value, hint).text_color(tone.ink),
            ))
            .child(
                row()
                    .justify_center()
                    .size(px(24.))
                    .flex_none()
                    .rounded(px(6.))
                    .hover(move |s| s.bg(mix(tone.fill, tone.ink, 0.14)))
                    .child(glyph(Icon::Close, quiet).size(px(20.)))
                    .tap(("close-field", side.0), cx, move |d: &mut Self| {
                        if d.view.filter == Some(side) {
                            d.clear_filter(side)
                        }
                        d.view.path = None
                    })
                    .role(Role::Button)
                    .aria_label("Close field"),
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
