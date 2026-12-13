use super::*;
/// The path as steps you can click. The empty space after it opens the location field.
pub(super) fn trail(ui: &mut Ui, area: Rect, side: Side, cx: &mut Cx) {
    let p = Palette::get(ui);
    let app = cx.app;
    let pane = app.pane(side);
    let y = area.center().y;
    let end = area.right();
    let mut x = area.left();
    let steps = crumbs::trail(&pane.path, &pane.home);
    let count = steps.len();
    let face_of = |i: usize| {
        if i + 1 == count {
            face::body_strong()
        } else {
            face::body()
        }
    };
    let widths: Vec<f32> = steps
        .iter()
        .enumerate()
        .map(|(i, step)| text::measure(ui, &step.name, face_of(i)) + 10.)
        .collect();
    const SLASH: f32 = 10.;
    // Keep the end of the path. Earlier steps fold into a menu.
    let mut first = count - 1;
    let mut room = end - x - widths[first];
    while first > 0 && room >= widths[first - 1] + SLASH {
        first -= 1;
        room -= widths[first] + SLASH;
    }
    let slash = |ui: &Ui, x: f32| {
        text::label(
            ui,
            pos2(x, y),
            Align2::CENTER_CENTER,
            "/",
            face::body(),
            p.ink_4,
        );
    };
    if first > 0 && room > 40. {
        let folded =
            IconButton::new(Icon::More, "Parent folders").show(ui, rect(x, y - 13., 24., 26.));
        menu::popup(&folded).show(|ui| {
            menu::begin(ui, 204.);
            for step in &steps[..first] {
                if menu::item(ui, Icon::Folder, &step.name, "") {
                    cx.emit(Action::Navigate(side, step.location.clone()));
                    ui.close();
                }
            }
        });
        slash(ui, x + 29.);
        x += 34.;
    }
    for (i, step) in steps.iter().enumerate().skip(first) {
        let last = i + 1 == count;
        let block = rect(x, y - 13., widths[i].min(end - x), 26.);
        let response = ui
            .interact(block, ui.make_persistent_id(("crumb", i)), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(step.location.label());
        if response.hovered() {
            row::fill(ui, block, row::Fill::Hover, false);
        }
        text::clipped(
            ui,
            block.shrink2(vec2(5., 0.)),
            &step.name,
            face_of(i),
            if (last && app.active == side) || response.hovered() {
                p.ink
            } else {
                p.ink_2
            },
        );
        if response.clicked() {
            if last {
                cx.view.ask(Dialog::GoTo(side), pane.path.label());
            } else {
                cx.emit(Action::Navigate(side, step.location.clone()));
            }
        }
        x += block.width();
        if !last && step.name != "/" {
            slash(ui, x + SLASH / 2.);
            x += SLASH;
        }
    }
    if end > x
        && ui
            .interact(
                Rect::from_min_max(pos2(x, area.top()), area.max),
                ui.make_persistent_id("location"),
                Sense::click(),
            )
            .on_hover_cursor(CursorIcon::Text)
            .on_hover_text("Go to folder")
            .clicked()
    {
        cx.view.ask(Dialog::GoTo(side), pane.path.label());
    }
}
