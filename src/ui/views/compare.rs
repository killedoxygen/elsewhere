use crate::{
    app::Comparison,
    ui::{
        actions::{Action, Cx},
        format,
        theme::{Palette, face},
        widgets::{
            button::{self, Tone},
            menu, rect, row, text,
        },
    },
    workspace::compare::{Change, Difference, Plan},
};
use eframe::egui::*;

pub fn show(ctx: &Context, cx: &mut Cx) {
    let mut close = false;
    let response = Modal::new(Id::unique("compare"))
        .frame(
            Frame::window(ctx.global_style().as_ref())
                .inner_margin(16)
                .corner_radius(12),
        )
        .show(ctx, |ui| {
            ui.set_width((ctx.content_rect().width() - 60.).min(680.));
            ui.spacing_mut().item_spacing.y = 0.;
            let p = Palette::get(ui);
            ui.label(RichText::new("Compare folders").font(face::heading()));
            ui.add_space(12.);
            match &cx.app.comparison {
                Comparison::Loading { .. } => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.add_space(8.);
                        ui.label("Checking names and file contents…");
                    });
                }
                Comparison::Error(error) => {
                    ui.label(RichText::new(error).color(p.danger));
                }
                Comparison::Closed => close = true,
                Comparison::Ready(plan) => review(ui, plan, cx, &mut close),
            }
            ui.add_space(12.);
            let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 28.), Sense::hover());
            if button::button(
                ui,
                rect(bar.left(), bar.top(), 76., 28.),
                "Cancel",
                Tone::Quiet,
            )
            .clicked()
            {
                close = true;
            }
            if let Comparison::Ready(plan) = &cx.app.comparison {
                let up = !cx.view.sync_download;
                let count = plan
                    .rows
                    .iter()
                    .filter(|r| r.checked && r.available(up))
                    .count();
                if count != 0 {
                    let label = format!(
                        "{} {}",
                        if up { "Upload" } else { "Download" },
                        format::count(count, "item", "items")
                    );
                    let width = button::button_width(ui, &label);
                    if button::button(
                        ui,
                        rect(bar.right() - width, bar.top(), width, 28.),
                        &label,
                        Tone::Primary,
                    )
                    .clicked()
                    {
                        cx.emit(Action::Sync(up));
                        close = true;
                    }
                }
            }
        });
    if close || response.should_close() {
        cx.view.dialog = None;
        cx.emit(Action::CloseCompare);
    }
}

fn review(ui: &mut Ui, plan: &Plan, cx: &mut Cx, close: &mut bool) {
    let p = Palette::get(ui);
    if let Some(index) = menu::switch(
        ui,
        &["Upload changes →", "← Download changes"],
        usize::from(cx.view.sync_download),
    ) {
        cx.view.sync_download = index == 1;
    }
    let up = !cx.view.sync_download;
    ui.add_space(8.);
    let dest = if up { &plan.remote } else { &plan.local };
    let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 24.), Sense::hover());
    let path = format!("To  {}", dest.label());
    text::clipped(ui, line, &path, face::body_strong(), p.ink);
    ui.interact(line, ui.scope_id().with("path"), Sense::hover())
        .on_hover_text(path);
    let list = &plan.rows;
    let available = list.iter().filter(|item| item.available(up)).count();
    let selected = list
        .iter()
        .filter(|item| item.available(up) && item.checked)
        .count();
    let (title, _) = ui.allocate_exact_size(vec2(ui.available_width(), 32.), Sense::hover());
    row::caption(
        ui,
        title,
        &format!(
            "{} · {} identical",
            format::count(list.len(), "difference", "differences"),
            plan.identical
        ),
    );
    if available != 0
        && row::caption_action(
            ui,
            title,
            if selected == available {
                "Select none"
            } else {
                "Select all"
            },
        )
        .clicked()
    {
        cx.emit(Action::CheckChange(None, selected != available));
    }
    if list.is_empty() {
        ui.add_space(15.);
        ui.label("Both folders have the same files.");
        ui.add_space(15.);
    }
    let limit = (ui.ctx().content_rect().height() - 305.).clamp(72., 380.);
    ScrollArea::vertical()
        .max_height(limit)
        .auto_shrink([false, true])
        .show_rows(ui, 28., list.len(), |ui, range| {
            for i in range {
                let item = &list[i];
                if difference(ui, item, up) {
                    cx.emit(Action::CheckChange(Some(i), !item.checked));
                }
            }
        });
    ui.add_space(10.);
    let count = list
        .iter()
        .filter(|r| r.checked && r.difference == Difference::Modified)
        .count();
    let hidden = if plan.hidden {
        "Hidden files included."
    } else {
        "Hidden files excluded."
    };
    ui.label(
        RichText::new(format!(
            "{}. Nothing will be deleted. {hidden}",
            format::count(count, "replacement", "replacements")
        ))
        .font(face::caption())
        .color(p.ink_2),
    );
    if ui.input(|i| i.key_pressed(Key::Escape)) {
        *close = true;
    }
}
fn difference(ui: &mut Ui, item: &Change, up: bool) -> bool {
    let p = Palette::get(ui);
    let enabled = item.available(up);
    let (area, response) = ui.allocate_exact_size(
        vec2(ui.available_width(), 28.),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    if enabled && response.hovered() {
        row::fill(ui, area, row::Fill::Hover, false);
    }
    let ink = if enabled { p.ink } else { p.ink_3 };
    let label = match item.difference {
        Difference::Unsupported => "Unsupported",
        Difference::Modified => "Replace",
        Difference::Local if !up => "Local only",
        Difference::Remote if up => "Remote only",
        _ => "New",
    };
    if enabled {
        let r = Rect::from_center_size(area.left_center() + vec2(12., 0.), Vec2::splat(15.));
        ui.painter().rect(
            r,
            4,
            if item.checked {
                p.accent_fill
            } else {
                p.surface
            },
            (
                1.,
                if item.checked {
                    p.accent_fill
                } else {
                    p.line_strong
                },
            ),
            StrokeKind::Inside,
        );
        if item.checked {
            crate::ui::icons::paint(
                ui,
                r.center(),
                crate::ui::icons::Icon::Check,
                Color32::WHITE,
            );
        }
    }
    let detail = area.width() >= 510.;
    if detail {
        let size = |entry: &Option<crate::files::Entry>| {
            entry.as_ref().map_or_else(
                || "—".into(),
                |entry| {
                    if entry.kind == crate::files::Kind::Folder {
                        "Folder".into()
                    } else {
                        format::bytes(entry.size)
                    }
                },
            )
        };
        let (from, to) = if up {
            (&item.local, &item.remote)
        } else {
            (&item.remote, &item.local)
        };
        let description = if item.difference == Difference::Modified {
            format!("{}  →  {}", size(to), size(from))
        } else if from.is_some() {
            size(from)
        } else {
            size(to)
        };
        text::label(
            ui,
            area.right_center() - vec2(108., 0.),
            Align2::RIGHT_CENTER,
            &description,
            face::caption(),
            p.ink_3,
        );
    }
    text::clipped(
        ui,
        area.with_min_x(area.left() + 28.)
            .with_max_x(area.right() - if detail { 260. } else { 96. }),
        &item.relative,
        face::body(),
        ink,
    );
    text::label(
        ui,
        area.right_center() - vec2(6., 0.),
        Align2::RIGHT_CENTER,
        label,
        face::caption(),
        if label == "Replace" && item.checked {
            p.accent
        } else {
            p.ink_3
        },
    );
    let meta = |entry: &Option<crate::files::Entry>| {
        entry.as_ref().map_or_else(
            || "Missing".to_string(),
            |e| format!("{}  {}", format::bytes(e.size), format::date(e.modified)),
        )
    };
    let info = area.with_min_x(area.right() - if detail { 250. } else { 96. });
    if ui.rect_contains_pointer(info) {
        return response
            .on_hover_text(format!(
                "{}\nLocal     {}\nRemote  {}",
                item.relative,
                meta(&item.local),
                meta(&item.remote)
            ))
            .clicked();
    }
    response.clicked()
}
