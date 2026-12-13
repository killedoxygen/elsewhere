use super::{App, style::*};
use crate::{
    files::Location,
    pane::{Nav, Side},
};
use eframe::egui::*;

fn breadcrumbs(path: &Location, home: &Location) -> Vec<(String, Location)> {
    let mut result = vec![];
    let mut next = Some(path.clone());
    while let Some(dir) = next {
        let name = if &dir == home {
            "~".to_owned()
        } else {
            match &dir {
                Location::Local(p) => p
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| p.display().to_string()),
                Location::Remote(p) => {
                    if p == "/" {
                        p.clone()
                    } else {
                        p.rsplit('/').next().unwrap().to_owned()
                    }
                }
            }
        };
        next = if &dir == home { None } else { dir.parent() };
        result.push((name, dir));
    }
    result.reverse();
    result
}

impl App {
    fn heading(&mut self, ui: &mut Ui, r: Rect, side: Side) {
        let c = Colors::new(ui);
        let y = r.center().y;
        let local = side == Side::Local;
        let compact = self.view.compact;
        let mut x = r.left() + if local || compact { 8. } else { 28. };
        if local && !self.view.sidebar_visible && !compact {
            if ui.ctx().content_rect().width() >= 960. {
                if action(
                    ui,
                    rect(x, y - 14., 28., 28.),
                    ic::SIDEBAR,
                    "Show sidebar",
                    true,
                )
                .clicked()
                {
                    self.view.sidebar = Some(true);
                }
                x += 28.;
            }
            self.transfer_button(ui, rect(x, y - 14., 28., 28.));
            x += 28.;
        }
        let mut right = r.right() - if local && !compact { 28. } else { 8. };
        if !compact {
            let menu = action(
                ui,
                rect(right - 28., y - 14., 28., 28.),
                ic::MORE,
                "Folder options",
                true,
            );
            Popup::menu(&menu)
                .gap(4.)
                .show(|ui| self.folder_menu(ui, side));
            right -= 34.;
        }
        if self.view.search == Some(side) {
            self.search_box(ui, rect(x, y - 14., right - x, 28.), side);
            return;
        }
        if !compact {
            if action(
                ui,
                rect(right - 28., y - 14., 28., 28.),
                ic::SEARCH,
                "Filter files",
                true,
            )
            .clicked()
            {
                self.open_search(side);
            }
            right -= 34.;
        }
        for (glyph, label, mode, enabled) in [
            (
                ic::LEFT,
                "Back",
                Nav::Back,
                !self.pane(side).back.is_empty(),
            ),
            (
                ic::RIGHT,
                "Forward",
                Nav::Forward,
                !self.pane(side).forward.is_empty(),
            ),
        ] {
            if action(ui, rect(x, y - 14., 28., 28.), glyph, label, enabled).clicked() {
                self.history(side, mode);
            }
            x += 28.;
        }
        if !compact {
            x += 6.;
            let name = if local {
                "Here".to_owned()
            } else {
                self.target.clone()
            };
            let wide = (width(ui, &name, font(12.5)) + 41.).min((right - x - 55.).clamp(60., 158.));
            let chip = rect(x, y - 12., wide, 24.);
            let button = ui
                .interact(chip, ui.make_persistent_id("source"), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            let open = Popup::is_id_open(ui.ctx(), Popup::default_response_id(&button));
            let ink = if local { c.text } else { c.accent };
            ui.painter()
                .rect_filled(chip, 12, if local { c.hover } else { c.selected });
            if button.hovered() || open {
                ui.painter().rect_stroke(
                    chip,
                    12,
                    (1., if local { c.raised_line } else { c.accent }),
                    StrokeKind::Inside,
                );
            }
            icon(
                ui,
                chip.left_center() + vec2(15., 0.),
                if local { ic::LAPTOP } else { ic::HOST },
                ink,
            );
            clipped(
                ui,
                rect(x + 29., chip.top(), wide - 34., 24.),
                &name,
                font(12.5),
                ink,
            );
            x += wide + 5.;
            Popup::menu(&button).gap(6.).show(|ui| {
                ui.spacing_mut().item_spacing.y = 1.;
                if local {
                    ui.set_width(204.);
                    let mut selected = None;
                    for (label, glyph, path) in &self.view.places {
                        let here = self.local.path == *path;
                        if menu_row(ui, *glyph, label, None, here).clicked() {
                            selected = Some(path.clone());
                            ui.close();
                        }
                    }
                    if let Some(path) = selected {
                        self.navigate(side, Nav::Go, path);
                    }
                } else {
                    ui.set_width(232.);
                    // The button already displays the alias. Keep the address on one line.
                    let detail = self
                        .hosts
                        .iter()
                        .find(|h| h.alias == name)
                        .map(|h| h.detail())
                        .filter(|d| !d.is_empty())
                        .unwrap_or_else(|| name.clone());
                    let (who, hover) =
                        ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::hover());
                    icon(ui, who.left_center() + vec2(18., 0.), ic::HOST, c.accent);
                    clipped(
                        ui,
                        rect(who.left() + 38., who.top(), who.width() - 46., ROW),
                        &detail,
                        font(12.5),
                        c.muted,
                    );
                    hover.on_hover_text(detail);
                    menu_gap(ui);
                    if menu_item(ui, ic::SWAP, "Change host…") {
                        self.open_connect();
                        ui.close();
                    }
                    if menu_item(ui, ic::REFRESH, "Reconnect") {
                        self.connect(self.target.clone());
                        ui.close();
                    }
                    menu_gap(ui);
                    if menu_row(ui, ic::EJECT, "Disconnect", Some(c.red), false).clicked() {
                        self.disconnect();
                        ui.close();
                    }
                }
            });
        }
        self.path_bar(ui, rect(x, y - 14., right - x, 28.), side);
    }

    fn path_bar(&mut self, ui: &mut Ui, r: Rect, side: Side) {
        let c = Colors::new(ui);
        let y = r.center().y;
        let mut x = r.left();
        let end = r.right();
        let path = &self.pane(side).path;
        let all = breadcrumbs(path, &self.pane(side).home);
        let n = all.len();
        let widths = all
            .iter()
            .enumerate()
            .map(|(i, (key, _))| {
                width(ui, key, if i + 1 == n { strong(13.) } else { font(13.) }) + 8.
            })
            .collect::<Vec<_>>();
        let mut start = n - 1;
        let mut room = end - x - widths[start];
        while start > 0 && room >= widths[start - 1] + 9. {
            start -= 1;
            room -= widths[start] + 9.;
        }
        if start > 0 && room > 40. {
            let more = action(
                ui,
                rect(x, y - 13., 24., 26.),
                ic::MORE,
                "Parent folders",
                true,
            );
            Popup::menu(&more).gap(6.).show(|ui| {
                ui.set_width(204.);
                ui.spacing_mut().item_spacing.y = 1.;
                for (name, dir) in &all[..start] {
                    if menu_item(ui, ic::FILES, name) {
                        self.navigate(side, Nav::Go, dir.clone());
                        ui.close();
                    }
                }
            });
            text(ui, pos2(x + 26., y), "/", font(13.), c.subdued);
            x += 38.;
        }
        for (i, (name, dir)) in all.into_iter().enumerate().skip(start) {
            let last = i + 1 == n;
            let block = rect(x, y - 13., widths[i].min(end - x), 26.);
            let hit = ui
                .interact(block, ui.make_persistent_id(("crumb", i)), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(dir.label());
            if hit.hovered() {
                ui.painter().rect_filled(block, 6, c.hover);
            }
            clipped(
                ui,
                block.shrink2(vec2(4., 0.)),
                &name,
                if last { strong(13.) } else { font(13.) },
                if (last && self.active == side) || hit.hovered() {
                    c.text
                } else {
                    c.muted
                },
            );
            if hit.clicked() {
                if last {
                    self.go_to(side);
                } else {
                    self.navigate(side, Nav::Go, dir);
                }
            }
            x += block.width();
            if !last && name != "/" {
                text(ui, pos2(x + 2., y), "/", font(13.), c.subdued);
                x += 9.;
            }
        }
        if end > x
            && ui
                .interact(
                    rect(x, y - 16., end - x, 32.),
                    ui.make_persistent_id("edit_path"),
                    Sense::click(),
                )
                .on_hover_cursor(CursorIcon::Text)
                .on_hover_text("Go to folder")
                .clicked()
        {
            self.go_to(side);
        }
    }

    fn search_box(&mut self, ui: &mut Ui, r: Rect, side: Side) {
        let c = Colors::new(ui);
        ui.painter()
            .rect(r, 7, c.raised, (1., c.raised_line), StrokeKind::Inside);
        icon(ui, r.left_center() + vec2(18., 0.), ic::SEARCH, c.muted);
        let hidden = self.show_hidden;
        let p = self.pane_mut(side);
        let edit = TextEdit::singleline(&mut p.search)
            .frame(Frame::NONE)
            .font(font(13.))
            .hint_text("Filter files")
            .align(Align2::LEFT_CENTER);
        let out = ui.place(
            Rect::from_min_max(r.min + vec2(36., 1.), r.max - vec2(32., 1.)),
            edit,
        );
        focus_ring(ui, r, 7, out.has_focus());
        if out.changed() {
            p.filter(hidden);
            p.scroll_to = Some(0);
        }
        if self.view.focus {
            out.request_focus();
            self.view.focus = false;
        }
        if action(
            ui,
            Rect::from_center_size(r.right_center() - vec2(16., 0.), vec2(26., 26.)),
            ic::CLOSE,
            "Close filter",
            true,
        )
        .clicked()
            || ui.input(|i| i.key_pressed(Key::Escape))
        {
            self.close_search();
        }
    }

    pub(super) fn browser(&mut self, ui: &mut Ui, r: Rect, side: Side) {
        let ui = &mut region(ui, r, side);
        // A click on the shared transfer button must keep its source pane.
        let send = Rect::from_center_size(self.view.seam, vec2(38., 38.));
        if ui.input(|i| {
            i.pointer.any_pressed()
                && i.pointer
                    .interact_pos()
                    .is_some_and(|p| r.contains(p) && !send.contains(p))
        }) && self.view.dialog.is_none()
            && !Popup::is_any_open(ui.ctx())
        {
            self.active = side;
        }
        let height = self.view.heading_height();
        self.heading(ui, rect(r.left(), r.top(), r.width(), height), side);
        if let Some(started) = self.view.opened[side as usize] {
            let t = super::reveal(ui, started.elapsed().as_secs_f32());
            ui.multiply_opacity(0.65 + 0.35 * t);
        }
        self.file_list(ui, r.with_min_y(r.top() + height), side);
    }
}
