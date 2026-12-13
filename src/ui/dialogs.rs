use super::{App, Dialog, style::*};
use crate::{
    files::Edit,
    pane::{Nav, Side},
};
use eframe::egui::*;

impl App {
    pub(super) fn dialog(&mut self, dialog: Dialog, value: String) {
        self.view.dialog = Some(dialog);
        self.view.value = value;
        self.view.focus = true;
    }
    pub(super) fn open_connect(&mut self) {
        self.reload_hosts();
        self.dialog(Dialog::Connect, String::new());
    }
    pub(super) fn go_to(&mut self, side: Side) {
        self.dialog(Dialog::GoTo(side), self.pane(side).path.label());
    }
    pub(super) fn open_search(&mut self, side: Side) {
        self.close_search();
        self.active = side;
        self.view.search = Some(side);
        self.view.focus = true;
    }
    pub(super) fn close_search(&mut self) {
        if let Some(side) = self.view.search.take() {
            let hidden = self.show_hidden;
            let p = self.pane_mut(side);
            p.search.clear();
            p.filter(hidden);
        }
    }

    pub(super) fn show_dialog(&mut self, ctx: &Context) {
        let Some(dialog) = self.view.dialog.clone() else {
            return;
        };
        let (heading, submit, hint) = match &dialog {
            Dialog::GoTo(_) => ("Go to folder", "Open", "Path or ~/folder"),
            Dialog::NewFolder(_) => ("New folder", "Create", "Folder name"),
            Dialog::Rename(..) => ("Rename", "Rename", "New name"),
            Dialog::Delete(..) => ("Delete permanently?", "Delete", ""),
            Dialog::Connect => (
                "Connect to a host",
                "Connect",
                "SSH alias or user@host:port",
            ),
            Dialog::Quit => ("Transfers in progress", "Cancel transfers", ""),
        };
        let mut accept = false;
        let mut close = false;
        let mut choice = None;
        let modal = Modal::new(Id::unique("dialog"))
            .frame(
                Frame::window(ctx.global_style().as_ref())
                    .inner_margin(16)
                    .corner_radius(10),
            )
            .backdrop_color(Color32::from_black_alpha(72));
        let response = modal.show(ctx, |ui| {
            let c = Colors::new(ui);
            ui.set_width((ctx.content_rect().width() - 70.).min(380.));
            ui.spacing_mut().item_spacing.y = 0.;
            ui.label(RichText::new(heading).font(strong(15.)).color(c.text));
            ui.add_space(10.);
            match &dialog {
                Dialog::Delete(_, name, _) => {
                    ui.label(
                        RichText::new(format!("Delete “{name}”? This cannot be undone."))
                            .color(c.muted),
                    );
                }
                Dialog::Quit => {
                    ui.label(
                        RichText::new("Close Elsewhere? Files already copied will stay in place.")
                            .color(c.muted),
                    );
                }
                _ => {
                    let well = Frame::new()
                        .fill(c.raised)
                        .stroke((1., c.raised_line))
                        .corner_radius(7)
                        .inner_margin(Margin::symmetric(10, 7))
                        .show(ui, |ui| {
                            TextEdit::singleline(&mut self.view.value)
                                .id_salt(heading)
                                .hint_text(hint)
                                .font(font(13.5))
                                .frame(Frame::NONE)
                                .margin(0)
                                .desired_width(f32::INFINITY)
                                .show(ui)
                        });
                    let mut out = well.inner;
                    focus_ring(ui, well.response.rect, 7, out.response.has_focus());
                    if self.view.focus {
                        out.response.request_focus();
                        out.state
                            .cursor
                            .set_char_range(Some(text::CCursorRange::select_all(&out.galley)));
                        out.state.store(ctx, out.response.id);
                        self.view.focus = false;
                    } else if out.response.lost_focus() && ctx.input(|i| i.key_pressed(Key::Enter))
                    {
                        accept = true;
                    }
                }
            }
            if matches!(dialog, Dialog::Connect) {
                let needle = self.view.value.to_lowercase();
                let aliases: Vec<_> = self
                    .hosts
                    .iter()
                    .map(|h| &h.alias)
                    .filter(|s| s.to_lowercase().contains(&needle))
                    .collect();
                if aliases.is_empty() && needle.is_empty() {
                    ui.add_space(10.);
                    ui.label(
                        RichText::new("Hosts from your SSH config will appear here.")
                            .color(c.faint)
                            .size(12.5),
                    );
                } else if !aliases.is_empty() {
                    ui.add_space(8.);
                    ScrollArea::vertical().max_height(6. * ROW).show_rows(
                        ui,
                        ROW,
                        aliases.len(),
                        |ui, range| {
                            for i in range {
                                let name = aliases[i];
                                let (r, resp) = ui.allocate_exact_size(
                                    vec2(ui.available_width(), ROW),
                                    Sense::click(),
                                );
                                if resp.hovered() {
                                    ui.painter().rect_filled(r, 8, c.hover);
                                }
                                icon(ui, r.left_center() + vec2(16., 0.), ic::HOST, c.muted);
                                clipped(
                                    ui,
                                    Rect::from_min_max(
                                        r.left_top() + vec2(32., 0.),
                                        r.right_bottom() - vec2(8., 0.),
                                    ),
                                    name,
                                    font(13.),
                                    c.text,
                                );
                                if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                    choice = Some(name.clone());
                                    accept = true;
                                }
                            }
                        },
                    );
                }
            }
            ui.add_space(12.);
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 32.), Sense::hover());
            let w = if matches!(dialog, Dialog::Quit) {
                138.
            } else {
                92.
            };
            if pill(
                ui,
                rect(r.right() - w - 92., r.top(), 84., 32.),
                "Cancel",
                Tone::Quiet,
            )
            .clicked()
            {
                close = true;
            }
            let tone = if matches!(dialog, Dialog::Delete(..) | Dialog::Quit) {
                Tone::Danger
            } else {
                Tone::Ink
            };
            accept |= pill(ui, rect(r.right() - w, r.top(), w, 32.), submit, tone).clicked();
        });
        if response.should_close() || close {
            self.view.dialog = None;
            return;
        }
        if !accept {
            return;
        }
        let value = choice.unwrap_or_else(|| self.view.value.clone());
        if let Dialog::NewFolder(side) | Dialog::Rename(side, _) = dialog
            && let Err(e) = self.pane(side).path.validate_child(&value)
        {
            self.notice(e.to_string());
            return;
        }
        self.view.dialog = None;
        match dialog {
            Dialog::Connect => self.connect(value),
            Dialog::GoTo(side) => {
                let pane = self.pane(side);
                self.navigate(side, Nav::Go, pane.path.resolve(&value, &pane.home));
            }
            Dialog::NewFolder(side) => self.edit(side, Edit::NewFolder(value)),
            Dialog::Rename(side, old) => {
                if value != old {
                    self.edit(side, Edit::Rename(old, value));
                }
            }
            Dialog::Delete(side, name, kind) => self.edit(side, Edit::Delete(name, kind)),
            Dialog::Quit => {
                for i in 0..self.jobs.len() {
                    self.cancel(i);
                }
                self.view.quitting = true;
            }
        }
    }
}
