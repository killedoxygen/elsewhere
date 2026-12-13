use super::*;
use crate::{
    app::Batch,
    ui::model::queue::{self, Group, Section},
};

pub(super) fn content_height(jobs: &[Job]) -> f32 {
    let groups = queue::sections(jobs);
    if groups.is_empty() {
        return 64.;
    }
    jobs.len() as f32 * metric::ROW
        + groups.len() as f32 * metric::SECTION
        + (groups.len() - 1) as f32 * 10.
        + 4.
}

pub(super) fn show(ui: &mut Ui, area: Rect, cx: &mut Cx) -> Option<Outcome> {
    let mut outcome = None;
    let mut list = surface::region(ui, area, "queue");
    list.spacing_mut().item_spacing.y = 0.;
    let sections = queue::sections(&cx.app.jobs);
    ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(&mut list, |ui| {
            for (i, section) in sections.iter().enumerate() {
                if i != 0 {
                    ui.add_space(10.);
                }
                header(ui, section, cx);
                // Reserve the entire section, then paint only its visible rows.
                let (_, rows) = ui.allocate_space(vec2(
                    ui.available_width(),
                    section.indices.len() as f32 * metric::ROW,
                ));
                let bounds = rows.intersect(ui.clip_rect());
                if !bounds.is_positive() {
                    continue;
                }
                let start = ((bounds.top() - rows.top()) / metric::ROW).floor() as usize;
                let end = ((bounds.bottom() - rows.top()) / metric::ROW).ceil() as usize;
                for (n, &index) in section.indices.iter().enumerate().take(end).skip(start) {
                    let area = rect(
                        rows.left(),
                        rows.top() + n as f32 * metric::ROW,
                        rows.width(),
                        metric::ROW,
                    );
                    if let Some(action) =
                        entry(ui, area, index, &cx.app.jobs[index], cx.view.frame.sidebar)
                    {
                        outcome = Some(action);
                    }
                }
            }
        });
    outcome
}

fn header(ui: &mut Ui, section: &Section, cx: &mut Cx) {
    let (_, title) = ui.allocate_space(vec2(ui.available_width(), metric::SECTION));
    let count = section.indices.len();
    let (label, action) = match section.group {
        Group::Review => (format!("Review · {count}"), None),
        Group::Paused => (
            format!("{count} paused"),
            Some(("Resume all", Action::Batch(Batch::Resume))),
        ),
        Group::Finished => ("Finished".into(), Some(("Clear", Action::ClearFinished))),
        Group::Active => {
            let rate = jobs::total_rate(&cx.app.jobs);
            let mut label = format!("{count} left");
            if let Some(rate) = rate {
                let with_rate = format!("{label} · {rate}");
                if text::measure(ui, &with_rate, face::caption()) < title.width() - 82. {
                    label = with_rate;
                }
            }
            (label, Some(("Pause all", Action::Batch(Batch::Pause))))
        }
    };
    row::caption(ui, title, &label);
    if let Some((name, action)) = action {
        let response = row::caption_action(ui, title, name);
        if response.clicked() {
            cx.emit(action);
        }
        if section.group == Group::Active {
            response.context_menu(|ui| {
                if crate::ui::widgets::menu::item(ui, Icon::Close, "Cancel all transfers", "") {
                    cx.emit(Action::Batch(Batch::Cancel));
                    ui.close();
                }
            });
        }
    }
}
