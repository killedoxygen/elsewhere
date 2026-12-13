//! A persistent receipt for fast transfers and a doorway to the queue for
//! longer ones. Read the queue's index, never walk the history to count jobs.
use super::*;
use queue::Group;

impl Desktop {
    pub(super) fn activity(&self, compact: bool, cx: &Context<Self>) -> Option<impl IntoElement> {
        let p = self.palette;
        let jobs = &self.app.jobs;
        let group = Group::ORDER
            .into_iter()
            .find(|&g| !jobs.group(g).is_empty())?;
        let rows = jobs.group(group);
        let count = rows.len();
        let latest = rows.get(count - 1)?;
        let job = &jobs[latest];
        let name = job.task.to.name().to_owned();
        let (icon, title, summary) = match group {
            Group::Active => (
                Icon::Transfers,
                format!("{count} in queue"),
                jobs::total_rate(jobs).unwrap_or(name),
            ),
            Group::Review => (Icon::Warning, format!("{count} for review"), name),
            Group::Failed => (Icon::Warning, format!("{count} failed"), name),
            Group::Paused => (Icon::Transfers, format!("{count} paused"), name),
            Group::Finished if matches!(job.status, Status::Done) => (
                Icon::Check,
                if job.task.upload() {
                    format!(
                        "Sent to {}",
                        paths::host_label(&self.app.book, job.target())
                    )
                } else {
                    "Downloaded".into()
                },
                name,
            ),
            Group::Finished => (Icon::Close, "Canceled".into(), name),
        };
        let ink = if matches!(group, Group::Review | Group::Failed) {
            p.danger
        } else {
            p.ink_2
        };
        let line = row()
            .gap(px(6.))
            .px(px(6.))
            .rounded(px(7.))
            .hover(move |s| s.bg(p.hover_side))
            .child(glyph(icon, ink).size(px(21.)));
        let line = if compact {
            line.h(px(30.)).child(detail(title, ink))
        } else {
            line.h(px(54.))
                .flex_none()
                .child(
                    col()
                        .flex_1()
                        .gap(px(1.))
                        .child(label("Transfers"))
                        .child(caption(format!("{title}   {summary}"), p)),
                )
                .child(glyph(Icon::Forward, p.ink_3).size(px(16.)))
        };
        Some(
            line.tap("activity", cx, |d| d.app.view.transfers = true)
                .tooltip(hint("Show transfers", p)),
        )
    }
}
