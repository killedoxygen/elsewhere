//! A tab identifies its location. The full address is available to edit or copy.
use super::*;

const START: f32 = 6.;
const ICON: f32 = 24. + 6.;
const NAME_GAP: f32 = 10.;
const MENU: f32 = FACE;
// The same tab keeps its mark and text in the same place in both states.
const WITH_MENU: f32 = START + 2. * FACE + 40.;
const WITH_ICON: f32 = WITH_MENU + ICON;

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
    words::crumbs::name(&tab.folder.path, &tab.folder.home)
}

struct Caption {
    handle: Option<Div>,
    name: Div,
    menu: bool,
}

impl Desktop {
    pub(super) fn close_button(&self, tab: &Tab, tone: Tone, cx: &Context<Self>) -> Stateful<Div> {
        let id = tab.id;
        let label = if tab.place == Place::Asking {
            "Close tab".to_owned()
        } else {
            format!("Close tab, {}", self.tab_name(tab))
        };
        end_button(Icon::Close, tone)
            .action(("close-tab", id), cx, Action::CloseTab(id))
            .button_label(label)
            .rail_hint(self, || {
                if id == self.app.folders.front(self.shown()).id {
                    self.keys("Close tab", Cmd::Close)
                } else {
                    "Close tab".to_owned()
                }
            })
    }

    // A background tab reserves the same space as the active tab's chevron.
    // Progress and sign-in messages use that space first.
    fn tab_caption(
        &self,
        tab: &Tab,
        width: f32,
        tone: Tone,
        peer: bool,
        status: Option<&str>,
    ) -> Caption {
        let menu = width >= WITH_MENU && tab.place != Place::Asking;
        let has_mark = width >= WITH_ICON || tab.ticked;
        let trailing = match status {
            Some(text) => GAP + self.wide(text, PLAIN),
            None if menu => MENU,
            None => 0.,
        };
        let end = if peer { START } else { FACE };
        let width = (width - START - end - trailing - if has_mark { ICON } else { 0. }).max(0.);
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
        let (first, gap, last) = match &leaf {
            Some(leaf) => split(width, self.wide(&name, STRONG), self.wide(leaf, PLAIN)),
            None => (width, 0., 0.),
        };
        let name = row()
            .w(px(width))
            .flex_none()
            .h(px(FACE))
            .child(label(name).font_weight(STRONG).w(px(first)).flex_none())
            .when_some(leaf.filter(|_| last > 0.), |r, leaf| {
                r.child(
                    label(leaf)
                        .w(px(last))
                        .flex_none()
                        .ml(px(gap))
                        .text_color(mix(tone.ink, tone.fill, 0.24)),
                )
            });
        let handle = has_mark.then(|| {
            let handle = row().w(px(ICON)).h(px(FACE)).flex_none();
            if tab.ticked {
                handle.child(glyph(Icon::Check, self.palette.ink_2))
            } else {
                handle.child(mark(icon, tab.is_here(), self.palette))
            }
        });
        Caption { handle, name, menu }
    }

    pub(super) fn tab_title(
        &self,
        tab: &Tab,
        width: f32,
        peer: bool,
        status: Option<String>,
    ) -> Div {
        let p = self.palette;
        let caption = self.tab_caption(tab, width, Tone::of(false, p), peer, status.as_deref());
        row()
            .h_full()
            .flex_1()
            .pl(px(START))
            .overflow_hidden()
            .when_some(caption.handle, |title, handle| {
                title.child(handle.when(!tab.ticked, |h| h.opacity(0.55)))
            })
            .child(caption.name)
            .when_some(status, |title, status| {
                title.child(word(status).ml(px(GAP)).text_color(p.accent))
            })
    }

    pub(super) fn tab_path(
        &self,
        tab: Div,
        side: PaneId,
        width: f32,
        tone: Tone,
        cx: &Context<Self>,
    ) -> Div {
        let front = self.app.folders.front(side);
        let id = front.id;
        let Caption { handle, name, menu } = self.tab_caption(front, width, tone, false, None);
        let mut tab = tab.pl(px(START));
        if let Some(handle) = handle {
            tab = tab.child(
                self.menu_button(handle, ("tab", id), Menu::Tab(id), cx)
                    .button_label("Tab options")
                    .context_menu(Menu::Past(side), cx)
                    .rail_hint(self, || match &front.place {
                        Place::Here => "This computer".into(),
                        Place::Asking => "Connection".into(),
                        Place::Host(host) => host.clone(),
                    }),
            );
        }
        if front.place == Place::Asking {
            return tab
                .child(
                    self.menu_button(name, ("connection-tab", id), Menu::Tab(id), cx)
                        .button_label("New tab options")
                        .rail_hint(self, || "New tab"),
                )
                .child(self.close_button(front, tone, cx));
        }
        let path = front.folder.path.label();
        let tooltip = match front.host() {
            Some(host) => format!("{host}  {path}"),
            None => path,
        };
        let title = name
            .tap(("address", id), cx, move |d: &mut Self| d.open_path(side))
            .button_label(format!("Edit path {tooltip}"))
            .rail_hint(self, || tooltip)
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |d, e: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    d.open_beside(side, e.position);
                    cx.notify()
                }),
            );
        tab = tab.child(title);
        if menu {
            let menu = end_button(Icon::ChevronDown, tone);
            tab = tab.child(
                self.menu_button(menu, ("ancestors", id), Menu::Ancestors(side), cx)
                    .button_label("Show path and enclosing folders")
                    .rail_hint(self, || "Show path and enclosing folders"),
            );
        }
        tab.child(self.close_button(front, tone, cx))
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
