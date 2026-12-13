use super::{App, style::*};
use crate::{
    app::{Job, Status},
    files::{Kind, Location},
    pane::{Nav, Side},
    transfer::Direction,
};
use eframe::egui::*;
use std::sync::atomic::Ordering::Relaxed;

fn pending(job: &Job) -> bool {
    matches!(job.status, Status::Running | Status::Waiting)
}

/// How far along, how fast, and the fraction when the size is known.
fn progress(job: &Job) -> (String, String, Option<f32>) {
    let n = job.progress.bytes.load(Relaxed);
    let elapsed = job
        .started
        .map_or(0.1, |start| start.elapsed().as_secs_f64().max(0.1));
    let rate = human_bytes((n as f64 / elapsed) as u64);
    let fraction = match job.progress.source.get() {
        Some((Kind::File, size)) if *size > 0 => Some((n as f32 / *size as f32).min(1.)),
        _ => None,
    };
    let amount = fraction.map_or_else(|| human_bytes(n), |f| format!("{}%", (f * 100.) as u32));
    (amount, format!("{rate}/s"), fraction)
}

fn glyph(job: &Job) -> Icon {
    let kind = job
        .progress
        .source
        .get()
        .map_or(job.task.kind, |&(kind, _)| kind);
    file_glyph(&job.task.name, kind)
}

// The same progress animation drives the inline meter and the running row.
fn progress_rect(ui: &Ui, r: Rect, fraction: Option<f32>) -> Rect {
    if let Some(f) = fraction {
        r.with_max_x(r.left() + r.width() * f)
    } else {
        let t = (ui.input(|i| i.time) * 2.4).sin() as f32;
        rect(
            r.left() + (t + 1.) * 0.35 * r.width(),
            r.top(),
            r.width() * 0.3,
            r.height(),
        )
    }
}

fn meter(ui: &Ui, r: Rect, fraction: Option<f32>) {
    let c = Colors::new(ui);
    ui.painter().rect_filled(r, 1, c.track);
    ui.painter()
        .rect_filled(progress_rect(ui, r, fraction), 1, c.send);
}

const QUEUE_HEAD: f32 = COLS + 4.;
const EMPTY_HEIGHT: f32 = 52.;

enum QueueAction {
    Cancel(usize),
    Visit(usize),
}

fn transfer_row(ui: &mut Ui, index: usize, job: &Job) -> Option<QueueAction> {
    let c = Colors::new(ui);
    let up = job.task.dir == Direction::Upload;
    let done = matches!(job.status, Status::Done);
    let (row, hit) = ui.allocate_exact_size(
        vec2(ui.available_width(), ROW),
        if done { Sense::click() } else { Sense::hover() },
    );
    let mut name = row.shrink2(vec2(32., 0.));
    let mark = row.right_center() - vec2(15., 0.);
    let running = matches!(job.status, Status::Running);
    let canceled = matches!(job.status, Status::Canceled);
    let direction = if up { "to" } else { "from" };
    let mut detail = format!("{direction} {}", job.host);
    let mut caption = String::new();
    let mut tone = c.faint;
    match &job.status {
        Status::Running => {
            let (amount, rate, fraction) = progress(job);
            ui.painter().rect_filled(row, 6, c.recess);
            ui.painter()
                .with_clip_rect(progress_rect(ui, row, fraction).intersect(ui.clip_rect()))
                .rect_filled(row, 6, c.selected);
            detail = format!("{amount} {detail} at {rate}");
            caption = amount;
            tone = c.accent;
        }
        Status::Waiting => {
            detail = format!("Queued {detail}");
            if row.width() > RAIL {
                caption = "Queued".into();
            }
        }
        Status::Done => {
            let bytes = human_bytes(job.progress.bytes.load(Relaxed));
            detail = format!("{bytes} {detail}");
            if row.width() > RAIL {
                caption = bytes;
            }
            if hit.hovered() {
                ui.painter().rect_filled(row, 6, c.hover);
                icon(ui, mark, ic::OPEN, c.text);
            } else {
                icon(ui, mark, ic::CHECK, c.green);
            }
        }
        Status::Failed(error) => {
            icon(ui, mark, ic::WARNING, c.red);
            detail = format!("Failed {detail}\n{error}");
        }
        Status::Canceled => {
            name.max.x = row.right() - 8.;
            caption = "Canceled".into();
            detail = format!("Canceled {detail}");
        }
    }
    if !caption.is_empty() {
        let label = ui.painter().text(
            name.right_center(),
            Align2::RIGHT_CENTER,
            caption,
            font(11.5),
            tone,
        );
        name.max.x = label.left() - 6.;
    }
    icon(
        ui,
        row.left_center() + vec2(16., 0.),
        if up { ic::ARROW_RIGHT } else { ic::ARROW_LEFT },
        if running { c.accent } else { c.faint },
    );
    clipped(
        ui,
        name,
        &job.task.name,
        font(13.),
        if canceled { c.faint } else { c.text },
    );

    if pending(job)
        && action(
            ui,
            Rect::from_center_size(mark, Vec2::splat(ROW)),
            ic::CLOSE,
            &format!("Cancel transfer {}", index + 1),
            true,
        )
        .clicked()
    {
        return Some(QueueAction::Cancel(index));
    }
    let mut tip = format!("{}\n{detail}", job.task.name);
    if done {
        let dest = if up {
            job.task.remote.clone()
        } else {
            job.task.local.display().to_string()
        };
        tip.push_str(&format!("\nOpen {dest}"));
        if hit
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(tip)
            .clicked()
        {
            return Some(QueueAction::Visit(index));
        }
    } else {
        hit.on_hover_text(tip);
    }
    None
}

impl App {
    fn running(&self) -> Option<&Job> {
        self.jobs
            .iter()
            .find(|j| matches!(j.status, Status::Running))
    }

    pub(super) fn transfer_toggle(&mut self, ui: &Ui, r: Rect) {
        let c = Colors::new(ui);
        let count = self.jobs.iter().filter(|j| pending(j)).count();
        let failures = self
            .jobs
            .iter()
            .filter(|j| matches!(j.status, Status::Failed(_)))
            .count();
        let active = self.view.transfers;
        let label = if active { "Files" } else { "Transfers" };
        let n = if count > 0 { count } else { failures };
        let suffix = if n == 0 || active {
            String::new()
        } else if n > 99 {
            " 99+".into()
        } else {
            format!(" {n}")
        };
        let label = format!("{label}{suffix}");
        let button = r.with_min_x((r.right() - width(ui, &label, font(12.)) - 32.).max(r.left()));
        let resp = ui
            .interact(button, ui.make_persistent_id("transfers"), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        let ink = if resp.hovered() {
            c.text
        } else if !active && failures > 0 {
            c.red
        } else if !active && count > 0 {
            c.accent
        } else {
            c.muted
        };
        if resp.hovered() {
            ui.painter().rect_filled(button, 6, c.hover);
        }
        icon(
            ui,
            button.left_center() + vec2(12., 0.),
            if active { ic::LEFT } else { ic::TRANSFERS },
            ink,
        );
        text(
            ui,
            button.left_center() + vec2(24., 0.),
            label,
            font(12.),
            ink,
        );
        if resp.clicked() {
            self.view.transfers = !active;
        }
        if !active && let Some(job) = self.running() {
            meter(
                ui,
                rect(
                    button.left() + 8.,
                    button.bottom() - 2.,
                    button.width() - 16.,
                    2.,
                ),
                progress(job).2,
            );
        }
    }

    // With no sidebar the same queue opens next to its header control.
    pub(super) fn transfer_button(&mut self, ui: &Ui, r: Rect) {
        let response = action(ui, r, ic::TRANSFERS, "Transfers", true);
        if response.clicked() {
            self.view.transfers = !self.view.transfers;
        }
        if !self.view.transfers
            && let Some(job) = self.running()
        {
            meter(
                ui,
                rect(r.left() + 5., r.bottom() - 3., r.width() - 10., 2.),
                progress(job).2,
            );
        }
        let mut open = self.view.transfers;
        Popup::from_response(&response)
            .gap(6.)
            .open_bool(&mut open)
            .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                ui.set_width(284.);
                let rows = if self.jobs.is_empty() {
                    EMPTY_HEIGHT
                } else {
                    ROW * self.jobs.len() as f32
                };
                let limit = (ui.ctx().content_rect().height() - 104.).min(420.);
                let height = (QUEUE_HEAD + rows).min(limit);
                let (bounds, _) = ui.allocate_exact_size(vec2(284., height), Sense::hover());
                self.queue(ui, bounds);
            });
        self.view.transfers = open;
    }

    /// The file being copied shows up where it will land, before it has landed.
    pub(super) fn incoming(&mut self, ui: &Ui, body: Rect, side: Side) -> bool {
        let Some(job) = self.running() else {
            return false;
        };
        let here = match &self.pane(side).path {
            Location::Local(p) => job.task.dir == Direction::Download && p == &job.task.local,
            Location::Remote(p) => job.task.dir == Direction::Upload && p == &job.task.remote,
        };
        if !here {
            return false;
        }
        let c = Colors::new(ui);
        let row = rect(body.left() + 6., body.top(), body.width() - 12., ROW);
        let hit = ui
            .interact(row, ui.make_persistent_id("incoming"), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text("Show transfer details");
        if hit.hovered() {
            ui.painter().rect_filled(row, 6, c.hover);
        }
        let (amount, rate, fraction) = progress(job);
        object(ui, row.left_center() + vec2(16., 0.), glyph(job), 0.8);
        let right = if body.width() >= 440. {
            text(
                ui,
                row.right_center() - vec2(112., 0.),
                if side == Side::Local {
                    "Downloading"
                } else {
                    "Uploading"
                },
                font(12.),
                c.faint,
            );
            row.right() - 124.
        } else {
            row.right() - 8.
        };
        let amount = ui.painter().text(
            pos2(right, row.center().y),
            Align2::RIGHT_CENTER,
            amount,
            font(11.5),
            c.accent,
        );
        let bar = rect(amount.left() - 34., row.center().y - 1.5, 28., 3.);
        meter(ui, bar, fraction);
        clipped(
            ui,
            rect(
                row.left() + 32.,
                row.top(),
                bar.left() - row.left() - 44.,
                ROW,
            ),
            &job.task.name,
            font(13.),
            c.faint,
        );
        if hit.on_hover_text(rate).clicked() {
            self.view.transfers = true;
        }
        true
    }

    pub(super) fn queue(&mut self, ui: &mut Ui, r: Rect) {
        let c = Colors::new(ui);
        let popup = !self.view.sidebar_visible;
        let mut header = rect(r.left(), r.top(), r.width(), if popup { ROW } else { COLS });
        if popup {
            header.max.x -= ROW;
            if action(
                ui,
                rect(header.right(), r.top(), ROW, ROW),
                ic::CLOSE,
                "Close transfers",
                true,
            )
            .clicked()
            {
                ui.close();
            }
        }
        let active = self.jobs.iter().filter(|job| pending(job)).count();
        if self.jobs.len() > active {
            header.max.x -= 46.;
            let clear = rect(header.right(), header.top(), 46., header.height());
            let hit = ui
                .interact(clear, ui.make_persistent_id("clear"), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text("Clear finished transfers");
            if hit.hovered() {
                ui.painter().rect_filled(clear, 6, c.hover);
            }
            ui.painter().text(
                clear.center(),
                Align2::CENTER_CENTER,
                "Clear",
                font(12.),
                if hit.hovered() { c.text } else { c.muted },
            );
            if hit.clicked() {
                self.jobs.retain(pending);
            }
        }
        let title = if active > 0 {
            let rate = self
                .running()
                .map(|job| progress(job).1)
                .unwrap_or_default();
            format!("{active} left    {rate}")
        } else {
            "Transfers".to_owned()
        };
        clipped(
            ui,
            header.shrink2(vec2(8., 0.)),
            &title,
            if popup { strong(13.) } else { font(12.) },
            if popup { c.text } else { c.faint },
        );
        let body = r.with_min_y(r.top() + QUEUE_HEAD);
        if self.jobs.is_empty() {
            let left = body.left_top() + vec2(8., 9.);
            text(ui, left, "No transfers yet", font(13.), c.muted);
            text(
                ui,
                left + vec2(0., 20.),
                "Select files to send.",
                font(12.),
                c.faint,
            );
            return;
        }

        // Active jobs keep FIFO order. Past jobs are most recent first.
        let indices: Vec<_> = (0..self.jobs.len())
            .filter(|&i| pending(&self.jobs[i]))
            .chain(
                (0..self.jobs.len())
                    .rev()
                    .filter(|&i| !pending(&self.jobs[i])),
            )
            .collect();
        let mut area = region(ui, body, "jobs");
        area.spacing_mut().item_spacing.y = 0.;
        let mut action = None;
        ScrollArea::vertical().show_rows(&mut area, ROW, indices.len(), |ui, range| {
            for &index in &indices[range] {
                if let Some(clicked) = transfer_row(ui, index, &self.jobs[index]) {
                    action = Some(clicked);
                }
            }
        });
        if let Some(QueueAction::Cancel(index)) = action {
            self.cancel(index);
        }
        if let Some(QueueAction::Visit(index)) = action {
            if popup {
                ui.close();
            }
            let job = &self.jobs[index];
            let (side, path) = match job.task.dir {
                Direction::Download => (Side::Local, Location::Local(job.task.local.clone())),
                Direction::Upload if self.connection.is_some() && self.target == job.host => {
                    (Side::Remote, Location::Remote(job.task.remote.clone()))
                }
                Direction::Upload => {
                    self.notice(format!("Connect to {} to open this folder.", job.host));
                    return;
                }
            };
            self.active = side;
            self.navigate(side, Nav::Go, path);
        }
    }
}
