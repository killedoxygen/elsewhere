use super::{App, Dialog, style::*};
use crate::{
    files::{Kind, Location},
    pane::{Column, Nav, Side},
};
use eframe::egui::*;

struct Columns {
    name: f32,
    size: f32,
    modified: Option<f32>,
    end: f32,
}
impl Columns {
    fn new(r: Rect) -> Self {
        let end = r.right() - 14.;
        let modified = (r.width() >= 440.).then_some(end - 104.);
        Self {
            name: r.left() + 40.,
            size: modified.map_or(end, |x| x - 12.),
            modified,
            end,
        }
    }
}

impl App {
    pub(super) fn file_list(&mut self, ui: &mut Ui, r: Rect, side: Side) {
        let c = Colors::new(ui);
        let columns = Columns::new(r);
        let top = r.top();
        let header = rect(r.left(), top, r.width(), COLS);
        let baseline = header.center().y;
        boundary(ui, header);
        for (sort, title, start, end) in [
            (Column::Name, "Name", r.left() + 14., columns.size - 76.),
            (Column::Size, "Size", columns.size - 56., columns.size),
            (
                Column::Modified,
                "Modified",
                columns.modified.unwrap_or(columns.end),
                columns.end,
            ),
        ] {
            if end <= start {
                continue;
            }
            let hit = Rect::from_min_max(pos2(start - 6., top + 4.), pos2(end + 6., top + COLS));
            let resp = ui
                .interact(hit, ui.make_persistent_id(title), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            let sorted = self.pane(side).column == sort;
            let col = if resp.hovered() {
                c.text
            } else if sorted {
                c.muted
            } else {
                c.faint
            };
            let numeric = sort == Column::Size;
            let caption = ui.painter().text(
                pos2(if numeric { end } else { start }, baseline),
                if numeric {
                    Align2::RIGHT_CENTER
                } else {
                    Align2::LEFT_CENTER
                },
                title,
                font(11.5),
                col,
            );
            if sorted {
                let at = if numeric {
                    caption.left_center() - vec2(9., 0.)
                } else {
                    caption.right_center() + vec2(9., 0.)
                };
                icon(
                    ui,
                    at,
                    if self.pane(side).descending {
                        ic::SORT_DOWN
                    } else {
                        ic::SORT_UP
                    },
                    col,
                );
            }
            if resp.clicked() {
                let hidden = self.show_hidden;
                let pane = self.pane_mut(side);
                pane.descending = if sorted {
                    !pane.descending
                } else {
                    sort != Column::Name
                };
                pane.column = sort;
                pane.sort(hidden);
                pane.scroll_to = Some(0);
            }
        }
        let total = self.pane(side).visible.len();
        let mut body = Rect::from_min_max(header.left_bottom() + vec2(0., 4.), r.max);
        let incoming = self.incoming(ui, body, side);
        if incoming {
            body.min.y += ROW;
        }
        if total == 0 && !incoming {
            let pane = self.pane(side);
            let caption = if pane.loading {
                "Loading…"
            } else if pane.search.is_empty() {
                "This folder is empty"
            } else {
                "No matching files"
            };
            ui.painter().text(
                body.center(),
                Align2::CENTER_CENTER,
                caption,
                font(13.),
                c.muted,
            );
        }
        let mut area = region(ui, body, "list");
        area.spacing_mut().item_spacing.y = 0.;
        let bg = area.interact(body, area.scope_id().with("background"), Sense::click());
        if bg.clicked() || bg.secondary_clicked() {
            self.pane_mut(side).clear_selection();
            self.active = side;
        }
        bg.context_menu(|ui| self.folder_menu(ui, side));
        let scroll_to = self.pane_mut(side).scroll_to.take();
        let mut scroll = ScrollArea::vertical()
            .id_salt("files")
            .auto_shrink([false, false]);
        if let Some(row) = scroll_to {
            scroll = scroll.vertical_scroll_offset((row as f32 * ROW - body.height() / 2.).max(0.));
        }
        scroll.show_rows(&mut area, ROW, total, |ui, range| {
            for i in range {
                let (row, response) = ui
                    .allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click_and_drag());
                if !ui.is_rect_visible(row) {
                    continue;
                }
                let pane = self.pane(side);
                let selected = pane.selected.contains(&i);
                let fill = row.shrink2(vec2(6., 0.));
                if selected {
                    // Neighbouring rows join into one block.
                    let above = if i > 0 && pane.selected.contains(&(i - 1)) {
                        0
                    } else {
                        6
                    };
                    let below = if pane.selected.contains(&(i + 1)) {
                        0
                    } else {
                        6
                    };
                    ui.painter().rect_filled(
                        fill,
                        CornerRadius {
                            nw: above,
                            ne: above,
                            sw: below,
                            se: below,
                        },
                        if self.active == side {
                            c.selected
                        } else {
                            c.idle
                        },
                    );
                } else if response.hovered() || response.context_menu_opened() {
                    ui.painter().rect_filled(fill, 6, c.hover);
                }
                let e = pane.at(i);
                let y = row.center().y;
                object(
                    ui,
                    pos2(row.left() + 22., y),
                    file_glyph(&e.name, e.kind),
                    if e.hidden { 0.55 } else { 1. },
                );
                let name = rect(
                    columns.name,
                    row.top(),
                    columns.size - columns.name - 76.,
                    ROW,
                );
                clipped(
                    ui,
                    name,
                    &e.name,
                    font(13.),
                    if e.hidden { c.muted } else { c.text },
                );
                let metadata = if selected { c.muted } else { c.faint };
                let (size, color) = if e.kind == Kind::File {
                    (human_bytes(e.size), metadata)
                } else {
                    ("—".to_owned(), c.subdued)
                };
                ui.painter().text(
                    pos2(columns.size, y),
                    Align2::RIGHT_CENTER,
                    size,
                    font(12.),
                    color,
                );
                if let Some(x) = columns.modified {
                    text(ui, pos2(x, y), date(e.modified), font(12.), metadata);
                }
                let response = if width(ui, &e.name, font(13.)) > name.width() {
                    response.on_hover_text(e.name.clone())
                } else {
                    response
                };
                if response.clicked() || response.secondary_clicked() || response.drag_started() {
                    self.active = side;
                    if response.clicked() || !selected {
                        let m = ui.input(|s| s.modifiers);
                        self.pane_mut(side).select(
                            i,
                            m.shift,
                            m.command && !response.drag_started(),
                        );
                    }
                }
                if response.drag_started() && self.connection.is_some() && !self.view.compact {
                    self.view.drag = Some(side);
                }
                if response.double_clicked() {
                    self.open_row(side, i);
                }
                response.context_menu(|ui| self.row_menu(ui, side, i));
            }
        });
    }

    fn row_menu(&mut self, ui: &mut Ui, side: Side, i: usize) {
        let pane = self.pane(side);
        if i >= pane.visible.len() {
            return;
        }
        let single = pane.selected.len() == 1;
        let e = pane.at(i);
        let can_open = side == Side::Local || e.kind == Kind::Folder || e.kind == Kind::Link;
        let path = pane.path.child(&e.name);
        let name = e.name.clone();
        let kind = e.kind;
        ui.set_width(204.);
        ui.spacing_mut().item_spacing.y = 1.;
        if single && can_open && menu_item(ui, ic::OPEN, "Open") {
            self.open_row(side, i);
            ui.close();
        }
        if self.connection.is_some() {
            let (glyph, label) = if side == Side::Local {
                (ic::ARROW_RIGHT, "Upload selection")
            } else {
                (ic::ARROW_LEFT, "Download selection")
            };
            if menu_row(ui, glyph, label, Some(Colors::new(ui).accent), false).clicked() {
                self.enqueue(side);
                ui.close();
            }
        }
        if !single {
            return;
        }
        menu_gap(ui);
        if menu_item(ui, ic::COPY, "Copy path") {
            ui.ctx().copy_text(path.label());
            ui.close();
        }
        if menu_item(ui, ic::RENAME, "Rename…") {
            self.dialog(Dialog::Rename(side, name.clone()), name.clone());
            ui.close();
        }
        menu_gap(ui);
        if menu_row(ui, ic::TRASH, "Delete…", Some(Colors::new(ui).red), false).clicked() {
            self.dialog(Dialog::Delete(side, name, kind), String::new());
            ui.close();
        }
    }

    pub(super) fn folder_menu(&mut self, ui: &mut Ui, side: Side) {
        ui.set_width(212.);
        ui.spacing_mut().item_spacing.y = 1.;
        if menu_item(ui, ic::FOLDER_PLUS, "New folder…") {
            self.dialog(Dialog::NewFolder(side), String::new());
            ui.close();
        }
        if self.pane(side).path.parent().is_some() && menu_item(ui, ic::UP, "Parent folder") {
            self.history(side, Nav::Go);
            ui.close();
        }
        if menu_item(ui, ic::GO_TO, "Go to folder…") {
            self.go_to(side);
            ui.close();
        }
        if menu_item(ui, ic::COPY, "Copy folder path") {
            ui.ctx().copy_text(self.pane(side).path.label());
            ui.close();
        }
        if let Location::Local(dir) = &self.pane(side).path
            && menu_item(ui, ic::OPEN, "Show in file manager")
        {
            if let Err(e) = open::that_detached(dir) {
                self.notice(e.to_string());
            }
            ui.close();
        }
        menu_gap(ui);
        if menu_item(
            ui,
            ic::EYE,
            if self.show_hidden {
                "Hide hidden files"
            } else {
                "Show hidden files"
            },
        ) {
            self.toggle_hidden();
            ui.close();
        }
        if menu_item(ui, ic::REFRESH, "Refresh") {
            self.refresh(side);
            ui.close();
        }
        if !self.view.sidebar_visible {
            menu_gap(ui);
            self.appearance(ui);
        }
        if side == Side::Remote {
            menu_gap(ui);
            if menu_row(
                ui,
                ic::EJECT,
                "Disconnect",
                Some(Colors::new(ui).red),
                false,
            )
            .clicked()
            {
                self.disconnect();
                ui.close();
            }
        }
    }

    pub(super) fn shortcuts(&mut self, ctx: &Context) {
        if self.view.dialog.is_some() || Popup::is_any_open(ctx) {
            return;
        }
        let side = self.active;
        let key = |key| ctx.input(|i| i.key_pressed(key));
        let m = ctx.input(|i| {
            i.events
                .iter()
                .find_map(|e| {
                    if let Event::Key {
                        pressed: true,
                        modifiers,
                        ..
                    } = e
                    {
                        Some(*modifiers)
                    } else {
                        None
                    }
                })
                .unwrap_or(i.modifiers)
        });
        if m.command && key(Key::K) {
            self.open_connect();
            return;
        }
        if ctx.text_edit_focused() {
            if key(Key::Escape) {
                self.close_search();
            }
            return;
        }
        if m.command && key(Key::J) {
            self.view.transfers = !self.view.transfers;
            return;
        }
        if m.command && key(Key::B) && ctx.content_rect().width() >= 960. {
            self.view.sidebar = Some(!self.view.sidebar_visible);
            return;
        }
        if self.connecting() && key(Key::Escape) {
            self.cancel_connect();
            return;
        }
        if key(Key::Tab) {
            self.active = if side == Side::Local {
                Side::Remote
            } else {
                Side::Local
            };
            return;
        }
        if side == Side::Remote && self.connection.is_none() {
            if m.command && (key(Key::F) || key(Key::L)) {
                self.open_connect();
            } else if key(Key::F5) || (m.command && key(Key::R)) {
                self.reload_hosts();
            }
            return;
        }
        let p = self.pane(side);
        let total = p.visible.len();
        let focus = p.focus;
        if m.command && key(Key::L) {
            self.go_to(side);
        } else if m.command && key(Key::F) {
            self.open_search(side);
        } else if m.command && (key(Key::H) || key(Key::Period)) {
            self.toggle_hidden();
        } else if key(Key::F5) || (m.command && key(Key::R)) {
            self.refresh(side);
            self.reload_hosts();
        } else if m.command && m.shift && key(Key::N) {
            self.dialog(Dialog::NewFolder(side), String::new());
        } else if m.command && key(Key::A) {
            self.pane_mut(side).selected = (0..total).collect();
        } else if m.alt && key(Key::ArrowLeft) {
            self.history(side, Nav::Back);
        } else if m.alt && key(Key::ArrowRight) {
            self.history(side, Nav::Forward);
        } else if key(Key::Backspace) || ((m.alt || m.command) && key(Key::ArrowUp)) {
            self.history(side, Nav::Go);
        } else if key(Key::Escape) {
            self.pane_mut(side).clear_selection();
            self.close_search();
        } else if key(Key::Enter) && m.command {
            self.enqueue(side);
        } else if key(Key::Enter)
            && let Some(i) = focus
        {
            self.open_row(side, i);
        } else if (key(Key::ArrowDown) || key(Key::ArrowUp) || key(Key::Home) || key(Key::End))
            && total > 0
        {
            let row = if key(Key::Home) {
                0
            } else if key(Key::End) {
                total - 1
            } else if key(Key::ArrowDown) {
                focus.map_or(0, |i| (i + 1).min(total - 1))
            } else {
                focus.unwrap_or(total).saturating_sub(1)
            };
            let p = self.pane_mut(side);
            p.select(row, m.shift, false);
            p.scroll_to = Some(row);
        } else if (key(Key::F2) || key(Key::Delete)) && p.selected.len() == 1 {
            let e = p.selection().next().unwrap();
            let name = e.name.clone();
            if key(Key::F2) {
                self.dialog(Dialog::Rename(side, name.clone()), name);
            } else {
                self.dialog(Dialog::Delete(side, name, e.kind), String::new());
            }
        }
    }
}
