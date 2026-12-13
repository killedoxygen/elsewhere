//! The queue. It lives in the sidebar, or in a popover when there is no sidebar.
mod entry;
mod list;
use crate::{
    app::{Job, Status},
    ui::{
        actions::{Action, Cx},
        icons::{self, Icon},
        model::jobs,
        theme::{Palette, face, metric},
        widgets::{button::IconButton, progress, rect, row, surface, text},
    },
};
use eframe::egui::*;
use entry::entry;
use list::content_height;

const POPOVER_WIDTH: f32 = 284.;

/// The transfers control for windows without a sidebar. Opens the queue beside itself.
pub fn button(ui: &Ui, area: Rect, cx: &mut Cx) {
    let response = IconButton::new(Icon::Transfers, "Transfers").show(ui, area);
    if response.clicked() {
        cx.view.transfers = !cx.view.transfers;
    }
    if !cx.view.transfers
        && let Some(job) = jobs::running(&cx.app.jobs)
    {
        // A copy is running while the queue is out of sight.
        progress::meter(
            ui,
            rect(area.left() + 5., area.bottom() - 3., area.width() - 10., 2.),
            jobs::pace(job).fraction,
        );
    }
    if cx.view.dialog.is_some() {
        return;
    }
    let mut open = cx.view.transfers;
    Popup::from_response(&response)
        .gap(6.)
        .open_bool(&mut open)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.set_width(POPOVER_WIDTH);
            let limit = (ui.ctx().content_rect().height() - 104.).min(420.);
            let height = content_height(&cx.app.jobs).min(limit);
            let (bounds, _) = ui.allocate_exact_size(vec2(POPOVER_WIDTH, height), Sense::hover());
            queue(ui, bounds, cx);
        });
    cx.view.transfers = open && cx.view.dialog.is_none();
}

enum Outcome {
    Cancel(usize),
    Visit(usize),
    Details(usize),
}

pub fn queue(ui: &mut Ui, area: Rect, cx: &mut Cx) {
    let p = Palette::get(ui);
    let app = cx.app;
    if app.jobs.is_empty() {
        text::label(
            ui,
            area.left_top() + vec2(8., 22.),
            Align2::LEFT_CENTER,
            "No transfers yet",
            face::body(),
            p.ink_2,
        );
        text::label(
            ui,
            area.left_top() + vec2(8., 42.),
            Align2::LEFT_CENTER,
            "Select files, then press the arrow.",
            face::detail(),
            p.ink_3,
        );
        return;
    }
    let on_side = cx.view.frame.sidebar;
    let outcome = list::show(ui, area, cx);
    match outcome {
        Some(Outcome::Cancel(index)) => cx.emit(Action::Cancel(index)),
        Some(Outcome::Details(index)) => {
            let job = &app.jobs[index];
            cx.view.ask(
                super::super::state::Dialog::Transfer(job.task.id),
                super::details::copy_name(job.task.to.name()),
            );
        }
        Some(Outcome::Visit(index)) => {
            if !on_side {
                cx.view.transfers = false;
            }
            cx.emit(Action::Visit(index));
        }
        None => (),
    }
}

/// A copy in flight, shown as a row in the folder it is landing in.
/// `size_right` and `modified_left` are the list's own column edges.
pub fn landing_row(
    ui: &Ui,
    area: Rect,
    job: &Job,
    size_right: f32,
    modified_left: Option<f32>,
    cx: &mut Cx,
) {
    let p = Palette::get(ui);
    let response = ui
        .interact(
            area,
            ui.make_persistent_id(("landing", job.task.id)),
            Sense::click(),
        )
        .on_hover_cursor(CursorIcon::PointingHand);
    if response.hovered() {
        row::fill(ui, area, row::Fill::Hover, false);
    }
    let pace = jobs::pace(job);
    icons::paint_object(ui, area.left_center() + vec2(16., 0.), jobs::icon(job), 0.5);
    if let Some(x) = modified_left {
        text::label(
            ui,
            pos2(x, area.center().y),
            Align2::LEFT_CENTER,
            if job.task.upload() {
                "Uploading"
            } else {
                "Downloading"
            },
            face::detail(),
            p.accent,
        );
    }
    let amount = text::label(
        ui,
        pos2(size_right, area.center().y),
        Align2::RIGHT_CENTER,
        &pace.amount,
        face::detail(),
        p.accent,
    );
    let bar = rect(amount.left() - 33., area.center().y - 1.5, 26., 3.);
    progress::meter(ui, bar, pace.fraction);
    text::clipped(
        ui,
        Rect::from_min_max(
            pos2(area.left() + 36., area.top()),
            pos2(bar.left() - 10., area.bottom()),
        ),
        job.task.to.name(),
        face::body(),
        p.ink_3,
    );
    if response.on_hover_text(pace.rate).clicked() {
        cx.view.transfers = true;
    }
}
