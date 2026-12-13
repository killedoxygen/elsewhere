//! Two folders side by side: what differs, and which way to copy it.
use crate::{
    app::Comparison,
    files::Kind,
    ui::{
        actions::{Action, Cx},
        format,
        icons::{self, Icon},
        model::paths,
        theme::{Palette, face, metric},
        widgets::{
            button::Tone,
            check,
            dialog::{self, Footer, Sheet},
            menu, progress, row,
            stop::{self, Stop},
            text,
        },
    },
    workspace::compare::{Change, Difference, Plan},
};
use eframe::egui::*;

pub fn show(ctx: &Context, cx: &mut Cx) {
    let mut close = matches!(cx.app.comparison, Comparison::Closed);
    let dismissed = Sheet::new("compare", "Compare folders")
        .width(620.)
        .show(ctx, |ui| {
            let p = Palette::get(ui);
            ui.add_space(10.);
            let mut send = None;
            match &cx.app.comparison {
                Comparison::Closed => (),
                Comparison::Loading { .. } => {
                    dialog::sentence(ui, "Comparing names and contents…");
                    ui.add_space(10.);
                    let (track, _) = ui.allocate_exact_size(vec2(180., 3.), Sense::hover());
                    progress::meter(ui, track, None);
                }
                Comparison::Error(error) => dialog::sentence_in(ui, error, p.danger),
                Comparison::Ready(plan) => send = review(ui, plan, cx),
            }
            let mut footer = Footer::new(ui);
            // Return answers with the default, the way it does in every other sheet.
            // A focused control owns Return. Ignore key repeat so opening a
            // comparison cannot immediately submit it as well.
            let enter = ui.memory(|m| m.focused().is_none())
                && ui.input(|i| {
                    i.events.iter().any(|e| {
                        matches!(
                            e,
                            Event::Key {
                                key: Key::Enter,
                                pressed: true,
                                repeat: false,
                                ..
                            }
                        )
                    })
                });
            if let Some((label, upload)) = send
                && (footer.action(ui, &label, Tone::Primary) || enter)
            {
                cx.emit(Action::Sync(upload));
                close = true;
            }
            close |= footer.action(ui, "Cancel", Tone::Quiet);
        });
    if close || dismissed {
        cx.view.dialog = None;
        cx.emit(Action::CloseCompare);
    }
}

/// The differences, ready to tick. Returns the label and direction of the send button, if any row is ticked.
fn review(ui: &mut Ui, plan: &Plan, cx: &mut Cx) -> Option<(String, bool)> {
    let p = Palette::get(ui);
    if let Some(index) = menu::switch(
        ui,
        &["Upload", "Download"],
        usize::from(cx.view.sync_download),
    ) {
        cx.view.sync_download = index == 1;
    }
    let upload = !cx.view.sync_download;
    ui.add_space(10.);
    // Source first, then where it is going. The destination is the one in ink.
    let (from, to) = if upload {
        (&plan.local, &plan.remote)
    } else {
        (&plan.remote, &plan.local)
    };
    for (node, strong) in [(from, false), (to, true)] {
        let place = paths::of(cx.app, node);
        stop::show(
            ui,
            &Stop {
                host: place.host.as_deref(),
                path: &place.path,
            },
            strong,
        );
    }

    let rows = &plan.rows;
    let available = rows.iter().filter(|r| r.available(upload)).count();
    let ticked = rows
        .iter()
        .filter(|r| r.available(upload) && r.checked)
        .count();
    let (title, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.), Sense::hover());
    row::caption(
        ui,
        title.translate(vec2(-8., 0.)),
        &format!(
            "{} · {} the same",
            format::count(rows.len(), "difference", "differences"),
            plan.identical
        ),
    );
    if available > 0 {
        let all = ticked == available;
        if row::caption_action(ui, title, if all { "Select none" } else { "Select all" }).clicked()
        {
            cx.emit(Action::CheckChange(None, !all));
        }
    }
    if rows.is_empty() {
        ui.add_space(8.);
        dialog::sentence(ui, "Both folders hold the same files.");
    }
    let limit = (ui.ctx().content_rect().height() - 330.).clamp(84., 364.);
    ScrollArea::vertical()
        .max_height(limit)
        .auto_shrink([false, true])
        .show_rows(ui, metric::ROW, rows.len(), |ui, range| {
            for index in range {
                let change = &rows[index];
                if difference(ui, change, upload) {
                    cx.emit(Action::CheckChange(Some(index), !change.checked));
                }
            }
        });
    ui.add_space(10.);
    let replaced = rows
        .iter()
        .filter(|r| r.checked && r.available(upload) && r.difference == Difference::Modified)
        .count();
    let mut note = String::from("Nothing is deleted.");
    if replaced > 0 {
        note.push_str(&format!(
            " {} will be replaced.",
            format::count(replaced, "file", "files")
        ));
    }
    note.push_str(if plan.hidden {
        " Hidden files are included."
    } else {
        " Hidden files are left out."
    });
    dialog::sentence_in(ui, &note, p.ink_3);
    (ticked > 0).then(|| {
        let verb = if upload { "Upload" } else { "Download" };
        (
            format!("{verb} {}", format::count(ticked, "item", "items")),
            upload,
        )
    })
}

/// One difference. True when its tick box was toggled.
fn difference(ui: &mut Ui, change: &Change, upload: bool) -> bool {
    let p = Palette::get(ui);
    let enabled = change.available(upload);
    let (area, response) = ui.allocate_exact_size(
        vec2(ui.available_width(), metric::ROW),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    if enabled && response.hovered() {
        row::fill(ui, area, row::Fill::Hover, false);
    }
    check::paint(
        ui,
        area.left_center() + vec2(14., 0.),
        change.checked,
        enabled,
    );
    let kind = change
        .local
        .as_ref()
        .or(change.remote.as_ref())
        .map_or(Kind::File, |entry| entry.kind);
    icons::paint_object(
        ui,
        area.left_center() + vec2(40., 0.),
        Icon::for_entry(&change.relative, kind),
        if enabled { 1. } else { 0.5 },
    );
    let (words, ink) = match change.difference {
        Difference::Unsupported => ("Can’t be copied".to_owned(), p.ink_3),
        Difference::Modified if change.checked => ("Replace".to_owned(), p.accent),
        Difference::Modified => ("Different".to_owned(), p.ink_3),
        _ if !enabled && upload => ("Remote only".into(), p.ink_3),
        _ if !enabled => ("Local only".into(), p.ink_3),
        _ => ("New".to_owned(), p.ink_3),
    };
    let label = text::label(
        ui,
        area.right_center() - vec2(10., 0.),
        Align2::RIGHT_CENTER,
        &words,
        face::detail(),
        ink,
    );
    // How big each side is, where there is room to say so.
    let mut right = label.left() - 12.;
    if area.width() >= 510. {
        let size = |entry: &Option<crate::files::Entry>| match entry {
            Some(entry) if entry.kind == Kind::Folder => "Folder".to_owned(),
            Some(entry) => format::bytes(entry.size),
            None => String::new(),
        };
        let (from, to) = if upload {
            (&change.local, &change.remote)
        } else {
            (&change.remote, &change.local)
        };
        let words = if change.difference == Difference::Modified {
            format!("{}  →  {}", size(to), size(from))
        } else if from.is_some() {
            size(from)
        } else {
            size(to)
        };
        text::label(
            ui,
            pos2(area.right() - 124., area.center().y),
            Align2::RIGHT_CENTER,
            &words,
            face::detail(),
            p.ink_3,
        );
        right = area.right() - 260.;
    }
    text::clipped_head(
        ui,
        Rect::from_min_max(
            pos2(area.left() + 58., area.top()),
            pos2(right, area.bottom()),
        ),
        &change.relative,
        face::body(),
        if enabled { p.ink } else { p.ink_3 },
    );
    let stamp = |entry: &Option<crate::files::Entry>| {
        entry.as_ref().map_or_else(
            || "not there".to_owned(),
            |e| format!("{}, {}", format::bytes(e.size), format::date(e.modified)),
        )
    };
    response
        .on_hover_text(format!(
            "{}\nLocal   {}\nRemote   {}",
            change.relative,
            stamp(&change.local),
            stamp(&change.remote)
        ))
        .clicked()
}
