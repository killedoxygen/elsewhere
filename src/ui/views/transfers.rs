//! The queue. It lives in the sidebar, or in a popover when there is no sidebar.
use crate::{
    app::{Job, Status},
    transfer::Direction,
    ui::{
        actions::{Action, Cx},
        icons::{self, Icon},
        model::jobs,
        theme::{Palette, face, metric},
        widgets::{button::IconButton, progress, rect, row, surface, text},
    },
};
use eframe::egui::*;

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
    cx.view.transfers = open;
}

fn content_height(list: &[Job]) -> f32 {
    if list.is_empty() {
        return 64.;
    }
    let waiting = list.iter().filter(|j| jobs::pending(j)).count();
    let finished = list.len() - waiting;
    let mut height = list.len() as f32 * metric::ROW;
    if waiting > 0 {
        height += metric::SECTION;
    }
    if finished > 0 {
        height += metric::SECTION;
    }
    if waiting > 0 && finished > 0 {
        height += 10.;
    }
    height + 4.
}

enum Outcome {
    Cancel(usize),
    Visit(usize),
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
    // Work still to do keeps its order. Finished work shows the newest first.
    let waiting: Vec<usize> = (0..app.jobs.len())
        .filter(|&i| jobs::pending(&app.jobs[i]))
        .collect();
    let finished: Vec<usize> = (0..app.jobs.len())
        .rev()
        .filter(|&i| !jobs::pending(&app.jobs[i]))
        .collect();
    let on_side = cx.view.frame.sidebar;
    let mut outcome = None;
    let mut list = surface::region(ui, area, "queue");
    list.spacing_mut().item_spacing.y = 0.;
    ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(&mut list, |ui| {
            let take = |ui: &mut Ui, h: f32| ui.allocate_space(vec2(ui.available_width(), h)).1;
            if !waiting.is_empty() {
                let rate = jobs::running(&app.jobs)
                    .map(|job| format!(" · {}", jobs::pace(job).rate))
                    .unwrap_or_default();
                let title = take(ui, metric::SECTION);
                row::caption(ui, title, &format!("{} left{rate}", waiting.len()));
                if row::caption_action(ui, title, "Cancel all").clicked() {
                    cx.emit(Action::CancelAll);
                }
                for &index in &waiting {
                    let area = take(ui, metric::ROW);
                    if ui.is_rect_visible(area) {
                        outcome =
                            entry(ui, area, index, &app.jobs[index], on_side).or(outcome.take());
                    }
                }
            }
            if !finished.is_empty() {
                if !waiting.is_empty() {
                    take(ui, 10.);
                }
                let title = take(ui, metric::SECTION);
                row::caption(ui, title, "Finished");
                if row::caption_action(ui, title, "Clear")
                    .on_hover_text("Clear finished transfers")
                    .clicked()
                {
                    cx.emit(Action::ClearFinished);
                }
                for &index in &finished {
                    let area = take(ui, metric::ROW);
                    if ui.is_rect_visible(area) {
                        outcome =
                            entry(ui, area, index, &app.jobs[index], on_side).or(outcome.take());
                    }
                }
            }
        });
    match outcome {
        Some(Outcome::Cancel(index)) => cx.emit(Action::Cancel(index)),
        Some(Outcome::Visit(index)) => {
            if !on_side {
                cx.view.transfers = false;
            }
            cx.emit(Action::Visit(index));
        }
        None => (),
    }
}

fn entry(ui: &mut Ui, area: Rect, index: usize, job: &Job, on_side: bool) -> Option<Outcome> {
    let p = Palette::get(ui);
    let done = matches!(job.status, Status::Done);
    let response = ui.interact(
        area,
        ui.make_persistent_id(("job", index)),
        if done { Sense::click() } else { Sense::hover() },
    );
    let hovered = ui.rect_contains_pointer(area);
    let toward = if job.task.dir == Direction::Upload {
        "to"
    } else {
        "from"
    };
    let mut detail = format!("{toward} {}", job.host);
    let mut status = String::new();
    let mut status_ink = p.ink_3;
    let mut name_ink = p.ink;
    let mark = area.right_center() - vec2(14., 0.);
    let mut right = area.right() - 8.;
    match &job.status {
        Status::Running => {
            let pace = jobs::pace(job);
            row::fill(ui, area, row::Fill::Current, on_side);
            progress::meter(
                ui,
                Rect::from_min_max(
                    pos2(area.left() + 36., area.bottom() - 4.),
                    pos2(area.right() - 10., area.bottom() - 2.),
                ),
                pace.fraction,
            );
            detail = format!("{} {detail} at {}", pace.amount, pace.rate);
            status = pace.amount;
            status_ink = p.accent;
        }
        Status::Waiting => {
            detail = format!("Waiting {detail}");
            status = "Waiting".into();
            name_ink = p.ink_2;
        }
        Status::Done => {
            detail = format!("{} {detail}", jobs::bytes_moved(job));
            if hovered {
                row::fill(ui, area, row::Fill::Hover, on_side);
                icons::paint(ui, mark, Icon::Open, p.ink);
            } else {
                icons::paint(ui, mark, Icon::Check, p.ok);
            }
            right = area.right() - 30.;
        }
        Status::Failed(error) => {
            icons::paint(ui, mark, Icon::Warning, p.danger);
            detail = format!("Failed {detail}\n{error}");
            right = area.right() - 30.;
        }
        Status::Canceled => {
            status = "Canceled".into();
            detail = format!("Canceled {detail}");
            name_ink = p.ink_3;
        }
    }
    let mut outcome = None;
    if jobs::pending(job) && hovered {
        // The status steps aside for the way out.
        right = area.right() - 30.;
        if IconButton::new(Icon::Close, &format!("Cancel transfer {}", index + 1))
            .on_side()
            .show(
                ui,
                Rect::from_center_size(mark, Vec2::splat(metric::CONTROL - 4.)),
            )
            .clicked()
        {
            outcome = Some(Outcome::Cancel(index));
        }
    } else if !status.is_empty() {
        let label = text::label(
            ui,
            pos2(right, area.center().y),
            Align2::RIGHT_CENTER,
            &status,
            face::caption(),
            status_ink,
        );
        right = label.left() - 8.;
    }
    icons::paint_object(
        ui,
        area.left_center() + vec2(18., 0.),
        jobs::icon(job),
        if matches!(job.status, Status::Canceled) {
            0.5
        } else {
            1.
        },
    );
    text::clipped(
        ui,
        Rect::from_min_max(
            pos2(area.left() + 36., area.top()),
            pos2(right, area.bottom()),
        ),
        &job.task.name,
        face::body(),
        name_ink,
    );
    let mut tip = format!("{}\n{detail}", job.task.name);
    if done {
        let (_, folder) = jobs::destination(job);
        tip.push_str(&format!("\nOpen {}", folder.label()));
        if response
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(tip)
            .clicked()
        {
            outcome = Some(Outcome::Visit(index));
        }
    } else {
        response.on_hover_text(tip);
    }
    outcome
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
        .interact(area, ui.make_persistent_id("landing"), Sense::click())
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
            if job.task.dir == Direction::Upload {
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
        &job.task.name,
        face::body(),
        p.ink_3,
    );
    if response.on_hover_text(pace.rate).clicked() {
        cx.view.transfers = true;
    }
}
