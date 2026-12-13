use super::*;
use metric::{INSET, ROW};
use std::ops::Range;

#[derive(Clone)]
struct DragFiles {
    side: Side,
    generation: u64,
    name: String,
    palette: Palette,
}
impl Render for DragFiles {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        surface(self.palette)
            .text_color(self.palette.ink)
            .font_family("Inter")
            .text_size(px(13.))
            .px(px(10.))
            .py(px(4.))
            .child(self.name.clone())
    }
}
impl Desktop {
    pub(super) fn files(&mut self, s: Side, cx: &Context<Self>) -> impl IntoElement {
        let width = self.layout.pane(s);
        let handle = &self.lists[s as usize];
        if let Some(i) = self.app.pane_mut(s).scroll_to.take() {
            handle.scroll_to_item(i, ScrollStrategy::Nearest);
        }
        let pane = self.app.pane(s);
        let total = pane.visible.len();
        let opacity = if self.app.view.preferences.reduce_motion || total > 2000 {
            1.
        } else {
            self.app.view.opened[s as usize].map_or(1., |t| {
                0.72 + 0.28 * (t.elapsed().as_secs_f32() / 0.1).min(1.)
            })
        };
        let body = col()
            .flex_1()
            .relative()
            .w_full()
            .opacity(opacity)
            .when(total == 0, |r| {
                r.items_center()
                    .justify_center()
                    .child(self.empty_folder(s, cx))
            })
            .when(total > 0, |r| {
                r.child(
                    uniform_list(
                        ("files", s as usize),
                        total,
                        cx.processor(move |this, range: Range<usize>, _, cx| {
                            range.map(|i| this.file_row(s, i, cx)).collect()
                        }),
                    )
                    .track_scroll(handle)
                    .size_full(),
                )
            });
        let pane = col()
            .id(("pane", s as usize))
            .w(px(width))
            .h_full()
            .pt(px(4.))
            .overflow_hidden()
            .child(self.arrivals(s, cx))
            .child(body)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, w, cx| {
                    this.focus.focus(w, cx);
                    this.app.active = s;
                    this.app.apply(Action::Deselect(s));
                    cx.notify()
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                    this.app.active = s;
                    this.open_menu(Menu::Folder(s), e.position);
                    cx.notify()
                }),
            );
        self.drop_target(pane, s, self.app.node(s), cx)
    }
    fn empty_folder(&self, side: Side, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let pane = self.app.pane(side);
        let mut message = col().items_center().gap(px(6.)).mb(px(24.));
        if pane.loading {
            return message.child(detail("Loading…", p.ink_3));
        }
        if !pane.search.is_empty() {
            return message
                .child(glyph(Icon::Search, p.ink_3).size(px(34.)))
                .child(label("No matches in this folder").font_weight(STRONG))
                .child(button("Clear filter", p).bg(p.pill).tap(
                    ("no-matches", side as usize),
                    cx,
                    move |d| d.clear_filter(side),
                ));
        }
        if !pane.entries.is_empty() {
            return message
                .child(glyph(Icon::Eye, p.ink_3).size(px(34.)))
                .child(label("Only hidden files").font_weight(STRONG))
                .child(button("Show hidden files", p).bg(p.pill).action(
                    ("show-hidden", side as usize),
                    cx,
                    Action::ToggleHidden(side),
                ));
        }
        let hint = if !self.connected() {
            "Open another folder or connect a server."
        } else if side == Side::Local {
            "Drag files here to download them."
        } else {
            "Drop files here to upload them."
        };
        message = message
            .child(glyph(Icon::Empty, p.ink_3).size(px(44.)))
            .child(label("Empty folder").font_weight(STRONG))
            .child(detail(hint, p.ink_2));
        if self.layout.height >= 485. {
            message = message.child(button("New folder", p).bg(p.pill).mt(px(7.)).tap(
                ("create", side as usize),
                cx,
                move |d| d.ask(Dialog::NewFolder(side), ""),
            ));
        }
        message
    }

    fn drop_target(
        &self,
        item: Stateful<Div>,
        s: Side,
        target: Node,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let p = self.palette;
        let external = (s == Side::Remote).then(|| target.clone());
        item.drag_over::<DragFiles>(move |style, drag, _, _| {
            if drag.side != s {
                style.bg(p.selected_idle)
            } else {
                style
            }
        })
        .drag_over::<ExternalPaths>(move |style, _, _, _| {
            if s == Side::Remote {
                style.bg(p.selected_idle)
            } else {
                style
            }
        })
        .on_drop(cx.listener(move |this, drag: &DragFiles, _, cx| {
            cx.stop_propagation();
            if s != drag.side
                && !this.comparing()
                && this.app.view.dialog.is_none()
                && this.app.pane(drag.side).generation == drag.generation
            {
                this.app.apply(Action::SendTo(drag.side, target.clone()));
                cx.notify()
            }
        }))
        .on_drop(cx.listener(move |this, paths: &ExternalPaths, _, cx| {
            cx.stop_propagation();
            if !this.comparing() && this.app.view.dialog.is_none() {
                this.app
                    .apply(Action::Drop(paths.0.to_vec(), external.clone()));
                cx.notify()
            }
        }))
    }

    fn file_row(&self, s: Side, i: usize, cx: &Context<Self>) -> Div {
        let pane = self.app.pane(s);
        if i >= pane.visible.len() {
            return div().h(px(ROW));
        }
        let e = pane.at(i);
        let selected = pane.selected.contains(&i);
        let p = self.palette;
        let active = s == self.app.active;
        let source = self.app.pane(s.opposite());
        let note = if self.connected() && !active && source.selected.len() == 1 {
            source
                .selection()
                .next()
                .and_then(|entry| workspace::counterpart::match_note(entry, e))
        } else {
            None
        };
        let arrival = self.app.view.arrivals[s as usize]
            .iter()
            .rev()
            .find(|(name, _)| name == &e.name);
        let mut line = row()
            .w_full()
            .h_full()
            .pl(px(4.))
            .pr(px(8.))
            .gap(px(8.))
            .rounded(px(6.))
            .when(!selected, |r| r.hover(move |style| style.bg(p.hover)))
            .when(selected, |r| {
                r.bg(if active { p.selected } else { p.selected_idle })
                    .when(i > 0 && pane.selected.contains(&(i - 1)), |r| {
                        r.rounded_t_none()
                    })
                    .when(pane.selected.contains(&(i + 1)), |r| r.rounded_b_none())
            })
            .child(object(if e.kind == Kind::Folder && s == Side::Local {
                Icon::LocalFolder
            } else {
                explorer::view::object_for(&e.name, e.kind)
            }));
        if !selected && let Some((_, time)) = arrival {
            let a = (1. - time.elapsed().as_secs_f32() / 0.65).max(0.).powi(2);
            line = line.bg(p.surface.blend(Rgba { a, ..p.selected }));
        }
        let name = row()
            .flex_1()
            .gap(px(6.))
            .overflow_hidden()
            .child(label(e.name.clone()))
            .when_some(note, |r, text| {
                r.child(caption(text, p).text_color(p.ink_2).max_w(relative(0.45)))
            })
            .when_some(e.target.as_ref(), |s, t| {
                s.child(
                    label(format!("to {t}"))
                        .max_w(relative(0.55))
                        .text_color(p.ink_3),
                )
            });
        let generation = pane.generation;
        let mut line = self
            .metadata(line.child(name), s, e)
            .id(i)
            .when(e.name.len() > 22, |r| r.tooltip(hint(e.name.clone(), p)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, w, cx| {
                    cx.stop_propagation();
                    this.focus.focus(w, cx);
                    this.app.active = s;
                    if event.click_count == 2 {
                        this.app.apply(Action::Open(s, i));
                    } else if !selected || event.modifiers.shift || event.modifiers.secondary(cx) {
                        this.app.apply(Action::Select {
                            side: s,
                            row: i,
                            extend: event.modifiers.shift,
                            toggle: event.modifiers.secondary(cx),
                            reveal: false,
                        });
                    }
                    cx.notify()
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.app.active = s;
                    if !selected {
                        this.app.pane_mut(s).select(i, false, false)
                    }
                    this.open_menu(Menu::File(s, i), e.position);
                    cx.notify()
                }),
            )
            .on_click(cx.listener(move |this, e: &ClickEvent, _, cx| {
                let m = e.modifiers();
                if e.click_count() == 1
                    && !m.shift
                    && !m.secondary(cx)
                    && this.app.pane(s).generation == generation
                {
                    this.app.pane_mut(s).select(i, false, false);
                    cx.notify()
                }
                cx.stop_propagation()
            }))
            .on_drag(
                DragFiles {
                    side: s,
                    generation,
                    name: if selected && pane.selected.len() > 1 {
                        format!("{} items", pane.selected.len())
                    } else {
                        e.name.clone()
                    },
                    palette: p,
                },
                |drag, _, _, cx| cx.new(|_| drag.clone()),
            );
        if e.kind == Kind::Folder
            && let Ok(folder) = self.app.node(s).child(&e.name)
        {
            line = self.drop_target(line, s, folder, cx)
        }
        div().w_full().h(px(ROW)).px(px(INSET)).child(line)
    }
    pub(super) fn metadata(&self, line: Div, s: Side, e: &crate::files::Entry) -> Div {
        let p = self.palette;
        line.child(
            detail(
                if e.kind == Kind::File {
                    format::bytes(e.size)
                } else {
                    String::new()
                },
                p.ink_3,
            )
            .w(px(64.))
            .flex_none()
            .text_right(),
        )
        .when(self.layout.pane(s) >= metric::MODIFIED_FROM, |r| {
            r.child(
                detail(format::date(e.modified), p.ink_3)
                    .w(px(108.))
                    .text_right()
                    .flex_none(),
            )
        })
    }
}
