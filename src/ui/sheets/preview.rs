//! Looking at a file without opening it, and at two files of one name side by side.
mod pdf;
use super::*;
use crate::model::Preview;
use engine::transfer::Node;
use kit::format;

const LINE: f32 = 21.;

fn viewport(height: f32, count: usize, more: bool) -> f32 {
    // The list needs a definite viewport. Measuring it from its children
    // makes the hit box as tall as the whole file and disables scrolling.
    let available = (height - 16. - if more { 26. } else { 0. }).max(LINE);
    (count.max(6) as f32 * LINE).min(available)
}

impl Desktop {
    /// What one side's reading of a file turned out to be, in a box of this height.
    fn read(&self, side: Side, height: f32, key: &'static str, cx: &Context<Self>) -> Div {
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
                let visible = viewport(height, lines.count(), *more);
                let lines = lines.clone();
                let width = 16. + 8. * lines.count().to_string().len() as f32;
                let list = gpui::list(state.as_ref().unwrap().1.clone(), move |index, _, _| {
                    row()
                        .items_start()
                        .min_h(px(LINE))
                        .line_height(px(LINE))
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
                .size_full();
                col()
                    .flex_none()
                    .overflow_hidden()
                    .rounded(px(kit::radius::FIELD))
                    .bg(p.field)
                    .py(px(8.))
                    .px(px(10.))
                    .child(
                        div()
                            .id(key)
                            .h(px(visible))
                            .flex_none()
                            .overflow_hidden()
                            .child(list),
                    )
                    .when(*more, |s| {
                        s.child(caption("The file goes on from here.", p).mt(px(8.)))
                    })
            }
            Preview::Pdf(_) => self.pdf_view(side, height, key, cx),
            Preview::LockedPdf(token, _, failed) => self.locked_pdf(side, *token, *failed, cx),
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
                            .rounded(px(kit::radius::CONTROL))
                            .with_animation(
                                ("preview-image", side as usize),
                                entrance(145),
                                |image, t| image.opacity(0.45 + 0.55 * t),
                            ),
                    )
            }
            Preview::Details(text) => col().overflow_hidden().child(
                div()
                    .id(key)
                    .max_h(px(height.max(LINE)))
                    .overflow_y_scroll()
                    .child(self.sentence("", text.clone())),
            ),
            _ => self.sentence("", "Reading the first of it…"),
        }
    }

    pub(super) fn scroll_preview(&self, side: Side, key: &str) {
        let Preview::Text(token, ..) = &self.app.preview[side as usize] else {
            return;
        };
        let lists = self.text_lists.borrow();
        let Some((_, state)) = lists[side as usize].as_ref().filter(|(id, _)| id == token) else {
            return;
        };
        let page = (state.viewport_bounds().size.height - px(LINE)).max(px(LINE));
        match key {
            "home" => state.scroll_to(ListOffset::default()),
            "end" => state.scroll_to_end(),
            "up" => state.scroll_by(-px(LINE)),
            "down" => state.scroll_by(px(LINE)),
            "pageup" => state.scroll_by(-page),
            "pagedown" => state.scroll_by(page),
            _ => {}
        }
    }

    pub(super) fn preview(&self, side: PaneId, node: Node, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let name = node.name().to_owned();
        let tab = self.app.folders.front(side);
        let pane = &tab.folder;
        let entry = pane
            .focus
            .filter(|&row| tab.row_node(row).as_ref() == Some(&node))
            .map(|row| pane.at(row));
        let mut facts = Vec::new();
        if let Preview::Picture(image) = &self.app.preview[Side::Left as usize] {
            let size = image.size(0);
            facts.push(format!("{} by {}", size.width.0, size.height.0));
        } else if let Some(entry) = entry {
            facts.push(entry.kind_label());
        }
        if let Some(entry) = entry {
            facts.push(format::bytes(entry.size));
        }
        let mut head = row().gap(px(10.)).child(
            col()
                .flex_1()
                .child(label(name).font_weight(STRONG))
                .when(!facts.is_empty(), |s| {
                    s.child(detail(facts.join(", "), p.ink_3))
                }),
        );
        let text = matches!(self.app.preview[Side::Left as usize], Preview::Text(..));
        if text {
            let file = node.clone();
            head = head.child(kit::secondary("Edit", p).tap(
                "edit-preview",
                cx,
                move |d: &mut Self| {
                    d.dismiss();
                    d.apply(Action::EditFile(file.clone()))
                },
            ));
        }
        if let Node::Local(path) = node
            && !text
            && entry.is_some_and(|e| e.kind == Kind::File)
        {
            head = head.child(kit::secondary("Open", p).tap(
                "open-preview",
                cx,
                move |d: &mut Self| {
                    d.dismiss();
                    d.apply(Action::ShowInSystem(path.clone()))
                },
            ));
        }
        // Never send a different selection if the listing refreshed mid-preview.
        if entry.is_some()
            && pane.selected.len() == 1
            && let Some(verb) = self.send_verb(side)
        {
            head = head.child(
                primary(verb, p).tap("send-preview", cx, move |d: &mut Self| {
                    d.dismiss();
                    d.apply(Action::Send(side))
                }),
            );
        }
        head = head.child(
            control(Icon::Close, p)
                .tap("close-preview", cx, Self::dismiss)
                .button_label("Close preview")
                .hint("Close preview (Esc)", p),
        );
        let max_height = if matches!(self.app.preview[0], Preview::Pdf(_)) {
            1080.
        } else {
            540.
        };
        let height = (self.layout.height - 150.).clamp(60., max_height);
        col()
            .gap(px(12.))
            .child(head)
            .child(self.read(Side::Left, height, "preview", cx))
    }

    /// The same name on both sides, each with what it is and which is newer said in words.
    pub(super) fn versions(
        &self,
        files: crate::model::Versions,
        shown: Side,
        cx: &Context<Self>,
    ) -> Div {
        let p = self.palette;
        let compact = self.layout.width < 760.;
        let name = files[0].file.name().to_owned();
        let side_name = |side| if side == Side::Left { "Left" } else { "Right" };
        let newer = match (files[0].stamp.modified, files[1].stamp.modified) {
            (Some(a), Some(b)) if a > b => Some(Side::Left),
            (Some(a), Some(b)) if b > a => Some(Side::Right),
            _ => None,
        };
        let mut height = (self.layout.height - 230.).clamp(56., 520.);
        if self
            .app
            .preview
            .iter()
            .any(|slot| matches!(slot, Preview::Pdf(_)))
        {
            height = (self.layout.height - if compact { 270. } else { 230. }).clamp(100., 1000.);
        }
        let mut tabs = row().gap(px(4.));
        let mut panes = row().items_start().gap(px(14.)).min_h_0();
        for side in [Side::Left, Side::Right] {
            let title = side_name(side);
            if compact {
                let files = files.clone();
                tabs = tabs.child(
                    button(title, p)
                        .when(shown == side, |tab| {
                            tab.bg(p.raised_hover).font_weight(STRONG)
                        })
                        .tap(("version", side as usize), cx, move |d: &mut Self| {
                            d.view.dialog = Some(Dialog::Versions(files.clone(), side));
                        }),
                );
                if side != shown {
                    continue;
                }
            }
            let version = &files[side as usize];
            let say = words::paths::sentence(&self.app, &version.file.parent());
            let age = match newer {
                Some(s) if s == side => "Newer, ",
                Some(_) => "Older, ",
                None => "",
            };
            let facts = format!(
                "{age}{}, {}",
                format::date(version.stamp.modified),
                format::bytes(version.stamp.size)
            );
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
                        cx,
                    ))
                    .child(
                        col()
                            .child(label(say).font_weight(STRONG))
                            .child(detail(facts, p.ink_3)),
                    ),
            );
        }
        let from = newer.unwrap_or(self.app.folders.side(self.shown()));
        let replace = if from == Side::Left {
            "Replace right file"
        } else {
            "Replace left file"
        };
        let copy = files.clone();
        let ready = self.app.preview.iter().all(|p| match p {
            Preview::Text(..) | Preview::Picture(_) => true,
            Preview::Pdf(pdf) => pdf.image().is_some(),
            _ => false,
        });
        col()
            .gap(px(12.))
            .child(
                row()
                    .gap(px(8.))
                    .child(label(name).font_weight(STRONG).flex_1())
                    .child(
                        control(Icon::Close, p)
                            .tap("close-versions", cx, Self::dismiss)
                            .button_label("Close comparison"),
                    ),
            )
            .when(compact, |c| c.child(tabs))
            .child(panes)
            .when(ready, |body| {
                body.child(
                    row()
                        .justify_end()
                        .gap(px(6.))
                        .child(kit::secondary("Keep both", p).tap(
                            "keep-both",
                            cx,
                            move |d: &mut Self| {
                                d.dismiss();
                                d.app.send_version(&copy, from, true)
                            },
                        ))
                        .child(primary(replace, p).tap(
                            "replace-other",
                            cx,
                            move |d: &mut Self| {
                                d.dismiss();
                                d.app.send_version(&files, from, false)
                            },
                        )),
                )
            })
    }
}
