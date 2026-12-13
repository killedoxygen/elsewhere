use super::*;

pub(super) fn entry(
    ui: &mut Ui,
    area: Rect,
    index: usize,
    job: &Job,
    on_side: bool,
) -> Option<Outcome> {
    let p = Palette::get(ui);
    let done = matches!(job.status, Status::Done);
    let response = ui.interact(
        area,
        ui.make_persistent_id(("job", job.task.id)),
        Sense::click(),
    );
    let hovered = ui.rect_contains_pointer(area);
    let toward = if job.task.upload() { "to" } else { "from" };
    let mut detail = format!("{toward} {}", job.target());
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
            if job.skipped != 0 {
                status = format!("{} skipped", job.skipped);
            }
            if hovered {
                row::fill(ui, area, row::Fill::Hover, on_side);
                icons::paint(ui, mark, Icon::Open, p.ink);
            } else {
                icons::paint(ui, mark, Icon::Check, p.ok);
            }
            right = area.right() - 30.;
        }
        Status::Paused => {
            status = "Paused".into();
            detail = "Click to resume".into();
        }
        Status::Conflict(_) => {
            status = "Review".into();
            status_ink = p.accent;
            detail = "Choose how to handle the existing name".into();
        }
        Status::Failed(error) => {
            status = "Retry".into();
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
        job.task.to.name(),
        face::body(),
        name_ink,
    );
    let mut tip = format!("{}\n{detail}", job.task.to.name());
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
        if response
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(tip)
            .clicked()
        {
            outcome = Some(Outcome::Details(index));
        }
    }
    outcome
}
