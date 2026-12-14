//! Looking at a file without opening it, and at two files of one name side by side.
use super::*;
use crate::model::Preview;
use engine::transfer::Node;
use kit::format;

impl Desktop {
    /// The entry on a side that has this name, from the folder in front.
    fn listed(&self, side: Side, name: &str) -> Option<&explorer::Entry> {
        self.app
            .pane(side)
            .entries
            .iter()
            .find(|entry| entry.name == name)
    }

    /// What one side's reading of a file turned out to be, in a box of this height.
    fn read(&self, side: Side, height: f32, key: &'static str) -> Div {
        let p = self.palette;
        match &self.app.preview[side as usize] {
            Preview::Text(token, lines, more) => {
                let mut lists = self.text_lists.borrow_mut();
                let state = &mut lists[side as usize];
                if state.as_ref().is_none_or(|(id, _)| id != token) {
                    *state = Some((
                        *token,
                        ListState::new(lines.count(), ListAlignment::Top, px(80.)),
                    ));
                }
                let lines = lines.clone();
                let width = 16. + 8. * lines.count().to_string().len() as f32;
                let list = gpui::list(state.as_ref().unwrap().1.clone(), move |index, _, _| {
                    row()
                        .items_start()
                        .min_h(px(21.))
                        .line_height(px(21.))
                        .w_full()
                        .child(
                            detail((index + 1).to_string(), p.ink_3)
                                .w(px(width))
                                .text_right()
                                .pr(px(12.))
                                .flex_none(),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(lines.get(index).unwrap_or_default().to_owned()),
                        )
                        .into_any_element()
                })
                .size_full()
                .with_sizing_behavior(ListSizingBehavior::Infer);
                col()
                    .max_h(px(height))
                    .rounded(px(7.))
                    .bg(p.surface)
                    .py(px(8.))
                    .px(px(10.))
                    .child(
                        div()
                            .id(key)
                            .min_h(px(21.))
                            .max_h(px(height - 42.))
                            .child(list),
                    )
                    .when(*more, |s| {
                        s.child(caption("The file goes on from here.", p).mt(px(8.)))
                    })
            }
            Preview::Picture(image) => {
                let native = image.size(0);
                col()
                    .items_center()
                    .h(px(height.min(native.height.0 as f32)))
                    .child(
                        img(image.clone())
                            .size_full()
                            .max_w(px(native.width.0 as f32))
                            .object_fit(ObjectFit::Contain)
                            .rounded(px(6.))
                            .with_animation(
                                ("preview-image", side as usize),
                                entrance(145),
                                |image, t| image.opacity(0.45 + 0.55 * t),
                            ),
                    )
            }
            Preview::Details(text) => self.sentence("", text.clone()),
            _ => self.sentence("", "Reading the first of it…"),
        }
    }

    pub(super) fn preview(&self, side: Side, node: Node, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let name = node.name().to_owned();
        let entry = self.listed(side, &name);
        let mut facts = Vec::new();
        if let Preview::Picture(image) = &self.app.preview[side as usize] {
            let size = image.size(0);
            facts.push(format!("{} by {}", size.width.0, size.height.0));
        } else if let Some(entry) = entry {
            facts.push(entry.kind_label());
        }
        if let Some(entry) = entry {
            facts.push(format::bytes(entry.size));
        }
        let across = side.opposite();
        let mut head = row()
            .gap(px(10.))
            .child(self.sentence(name, facts.join(", ")).flex_1());
        let text = matches!(self.app.preview[side as usize], Preview::Text(..));
        if text {
            let file = node.clone();
            head = head.child(button("Edit", p).bg(p.pill).font_weight(STRONG).tap(
                "edit-preview",
                cx,
                move |d: &mut Self| {
                    d.dismiss();
                    d.apply(Action::EditFile(file.clone()))
                },
            ));
        }
        if self.app.listing(across) {
            let here = self.app.folders.front(side).is_here();
            let there = self.app.folders.front(across).is_here();
            let verb = match (here, there) {
                (true, false) => "Upload",
                (false, true) => "Download",
                _ => "Copy across",
            };
            head = head.child(
                primary(verb, p).tap("send-preview", cx, move |d: &mut Self| {
                    d.dismiss();
                    d.apply(Action::Send(side))
                }),
            );
        }
        let height = (self.layout.height - 150.).min(540.);
        col()
            .gap(px(12.))
            .child(head)
            .child(self.read(side, height, "preview"))
    }

    /// The same name on both sides, each with what it is and which is newer said in words.
    pub(super) fn versions(&self, name: &str, shown: Side, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let app = &self.app;
        let compact = self.layout.width < 760.;
        let place = |side: Side| {
            let tab = app.folders.front(side);
            match tab.host() {
                Some(host) => format!("on {}", words::paths::host_label(&app.book, host)),
                None => "here".to_owned(),
            }
        };
        let entries = [Side::Left, Side::Right].map(|side| self.listed(side, name));
        let newer = match entries {
            [Some(a), Some(b)] if a.modified > b.modified => Some(Side::Left),
            [Some(a), Some(b)] if b.modified > a.modified => Some(Side::Right),
            _ => None,
        };
        let height = (self.layout.height - 230.).min(520.);
        let mut tabs = row().gap(px(4.));
        let mut panes = row().items_start().gap(px(14.)).min_h_0();
        for side in [Side::Left, Side::Right] {
            let mut title = place(side);
            title[..1].make_ascii_uppercase();
            if compact {
                let name = name.to_owned();
                tabs = tabs.child(
                    button(title.clone(), p)
                        .when(shown == side, |tab| tab.bg(p.pill).font_weight(STRONG))
                        .tap(("version", side as usize), cx, move |d: &mut Self| {
                            d.view.dialog = Some(Dialog::Versions(name.clone(), side));
                        }),
                );
                if side != shown {
                    continue;
                }
            }
            let say = match newer {
                Some(s) if s == side => format!("{title}, newer"),
                Some(_) => format!("{title}, older"),
                None => title,
            };
            let facts = entries[side as usize].map_or(String::new(), |entry| {
                format!(
                    "{}, {}",
                    format::date(entry.modified),
                    format::bytes(entry.size)
                )
            });
            // Each version scrolls on its own.
            panes = panes.child(
                col()
                    .gap(px(8.))
                    .flex_1()
                    .min_w_0()
                    .child(self.read(
                        side,
                        height,
                        if side == Side::Left {
                            "version-left"
                        } else {
                            "version-right"
                        },
                    ))
                    .child(self.sentence(say, facts)),
            );
        }
        let from = newer.unwrap_or(app.folders.active);
        let replace = format!("Replace the one {}", place(from.opposite()));
        let file = name.to_owned();
        let other = name.to_owned();
        col()
            .gap(px(12.))
            .child(self.sentence(
                name,
                format!("{} and {}", place(Side::Left), place(Side::Right)),
            ))
            .when(compact, |c| c.child(tabs))
            .child(panes)
            .child(
                row()
                    .justify_end()
                    .gap(px(6.))
                    .child(button("Keep both", p).bg(p.pill).font_weight(STRONG).tap(
                        "keep-both",
                        cx,
                        move |d: &mut Self| d.send_version(from, &file, true),
                    ))
                    .child(
                        primary(replace, p).tap("replace-other", cx, move |d: &mut Self| {
                            d.send_version(from, &other, false)
                        }),
                    ),
            )
    }

    /// Send one side's file of this name across, beside the other one or over it.
    fn send_version(&mut self, from: Side, name: &str, keep_both: bool) {
        self.dismiss();
        let (Some(source), Some(to)) = (self.app.node(from), self.app.node(from.opposite())) else {
            return;
        };
        let Ok(file) = source.child(name) else { return };
        if keep_both {
            let copy = crate::model::copy_name(name);
            self.app.send_as(file, to, &copy);
        } else {
            self.app.replace(file, to);
        }
    }
}
