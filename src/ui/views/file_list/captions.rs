use super::*;

pub(super) fn captions(ui: &Ui, head: Rect, columns: &Columns, side: Side, cx: &mut Cx) {
    let p = Palette::get(ui);
    let app = cx.app;
    let pane = app.pane(side);
    let y = head.center().y - 1.;
    for (column, title, from, to) in [
        (
            Column::Name,
            "Name",
            head.left() + 16.,
            head.left() + 16. + 56.,
        ),
        (
            Column::Size,
            "Size",
            columns.size_right - 56.,
            columns.size_right,
        ),
        (
            Column::Modified,
            "Modified",
            columns.modified.unwrap_or(f32::NAN),
            columns.modified.unwrap_or(f32::NAN) + 80.,
        ),
    ] {
        if from.is_nan() {
            continue;
        }
        let hit = Rect::from_min_max(
            pos2(from - 6., head.top() + 2.),
            pos2(to + 6., head.bottom()),
        );
        let response = ui
            .interact(hit, ui.make_persistent_id(title), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        let sorted = pane.column == column;
        let ink = if response.hovered() {
            p.ink
        } else if sorted {
            p.ink_2
        } else {
            p.ink_3
        };
        // Numbers hang from the right edge, so their caption does too.
        let numeric = column == Column::Size;
        let caption = text::label(
            ui,
            pos2(if numeric { to } else { from }, y),
            if numeric {
                Align2::RIGHT_CENTER
            } else {
                Align2::LEFT_CENTER
            },
            title,
            face::caption(),
            ink,
        );
        if sorted {
            let at = if numeric {
                caption.left_center() - vec2(9., 0.)
            } else {
                caption.right_center() + vec2(9., 0.)
            };
            let icon = if pane.descending {
                Icon::SortDown
            } else {
                Icon::SortUp
            };
            icons::paint(ui, at, icon, ink);
        }
        if response.clicked() {
            cx.emit(Action::Sort(side, column));
        }
    }
    // What is here, or what is chosen, said once where the eye already is.
    let chosen = pane.selected.len();
    let tally = if chosen > 0 {
        let size = pane
            .selection()
            .try_fold(0u64, |sum, e| {
                (e.kind == Kind::File).then(|| sum.saturating_add(e.size))
            })
            .map(|n| format!(" · {}", format::bytes(n)))
            .unwrap_or_default();
        format!("{chosen} selected{size}")
    } else {
        format::count(pane.visible.len(), "item", "items")
    };
    let right = columns.name_end;
    if text::measure(ui, &tally, face::caption()) < right - head.left() - 96. {
        text::label(
            ui,
            pos2(right, y),
            Align2::RIGHT_CENTER,
            &tally,
            face::caption(),
            if chosen > 0 && app.active == side {
                p.accent
            } else {
                p.ink_3
            },
        );
    }
}
