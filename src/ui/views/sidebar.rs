//! The sidebar: the Files / Transfers switch, then places and hosts, or the queue.
use super::transfers;
use crate::{
    pane::Side,
    ui::{
        actions::{Action, Cx},
        icons::{self, Icon},
        model::jobs,
        theme::{Palette, face, metric},
        widgets::{
            button::{self, IconButton},
            rect, row, surface, text,
        },
    },
};
use eframe::egui::*;

pub fn show(ui: &mut Ui, area: Rect, cx: &mut Cx) {
    let p = Palette::get(ui);
    ui.painter().rect_filled(area, 0, p.side);
    surface::rule(ui, area.right_top(), area.right_bottom(), p.line);
    let ui = &mut surface::region(ui, area, "sidebar");
    let head = area.with_max_y(area.top() + metric::TOOLBAR);
    tabs(ui, head, cx);
    // Settings keep one place at the foot, whichever side of the switch is showing.
    let foot = Rect::from_min_max(
        pos2(area.left() + 8., area.bottom() - 8. - metric::ROW),
        area.right_bottom() - vec2(8., 8.),
    );
    let settings = Entry {
        icon: Icon::Sliders,
        label: "Settings",
        current: false,
        connected: false,
        quiet: false,
    }
    .show(ui, foot);
    options(&settings, cx);
    let content = Rect::from_min_max(
        pos2(area.left() + 8., head.bottom()),
        pos2(foot.right(), foot.top() - 8.),
    );
    if cx.view.transfers {
        transfers::queue(ui, content, cx);
    } else {
        shortcuts(ui, content, cx);
    }
}

fn tabs(ui: &Ui, head: Rect, cx: &mut Cx) {
    let p = Palette::get(ui);
    let y = head.center().y;
    let mut x = head.left() + 8.;
    let waiting = cx.app.jobs.iter().filter(|j| jobs::pending(j)).count();
    let failed = cx
        .app
        .jobs
        .iter()
        .filter(|j| {
            matches!(
                j.status,
                crate::app::Status::Failed(_) | crate::app::Status::Conflict(_)
            )
        })
        .count();
    let badge = if waiting > 0 {
        Some((short_count(waiting), p.accent_fill))
    } else if failed > 0 && !cx.view.transfers {
        Some((short_count(failed), p.danger))
    } else {
        None
    };
    let (files, wide) = button::tab(ui, pos2(x, y), "Files", None, !cx.view.transfers, None);
    x += wide + 2.;
    let (queue, _) = button::tab(ui, pos2(x, y), "Transfers", None, cx.view.transfers, badge);
    if files.clicked() {
        cx.view.transfers = false;
    }
    if queue.clicked() {
        cx.view.transfers = true;
    }
    let toggle = rect(
        head.right() - 8. - metric::CONTROL,
        y - metric::CONTROL / 2.,
        metric::CONTROL,
        metric::CONTROL,
    );
    if IconButton::new(Icon::Sidebar, "Hide sidebar")
        .on_side()
        .show(ui, toggle)
        .clicked()
    {
        cx.view.sidebar = Some(false);
    }
}

fn short_count(n: usize) -> String {
    if n > 99 { "99+".into() } else { n.to_string() }
}

struct Entry<'a> {
    icon: Icon,
    label: &'a str,
    /// This is where a pane is right now.
    current: bool,
    /// The host the remote pane is connected to.
    connected: bool,
    quiet: bool,
}

impl Entry<'_> {
    fn show(&self, ui: &Ui, area: Rect) -> Response {
        let p = Palette::get(ui);
        let response = ui
            .interact(
                area,
                ui.make_persistent_id((self.icon, self.label)),
                Sense::click(),
            )
            .on_hover_cursor(CursorIcon::PointingHand);
        if self.current {
            row::fill(ui, area, row::Fill::Current, true);
        } else if response.hovered() {
            row::fill(ui, area, row::Fill::Hover, true);
        }
        icons::paint(
            ui,
            area.left_center() + vec2(18., 0.),
            self.icon,
            if self.connected { p.accent } else { p.ink_2 },
        );
        let room = area.width() - 36. - if self.connected { 30. } else { 8. };
        let face = if self.current {
            face::body_strong()
        } else {
            face::body()
        };
        text::clipped(
            ui,
            rect(area.left() + 36., area.top(), room, area.height()),
            self.label,
            face.clone(),
            if self.quiet { p.ink_3 } else { p.ink },
        );
        if response.hovered() && text::measure(ui, self.label, face) > room {
            return response.on_hover_text(self.label.to_owned());
        }
        response
    }
}

fn shortcuts(ui: &mut Ui, content: Rect, cx: &mut Cx) {
    let app = cx.app;
    let mut area = surface::region(ui, content, "places");
    area.spacing_mut().item_spacing.y = 0.;
    ScrollArea::vertical().show(&mut area, |ui| {
        let take = |ui: &mut Ui, h: f32| ui.allocate_space(vec2(ui.available_width(), h)).1;
        let title = take(ui, metric::SECTION);
        row::caption(ui, title, "Places");
        // Keep the open folder in sight even when it is not one of the standard places.
        let here = &app.local.path;
        let current_pair = app.pair();
        let mut elsewhere = (!cx.view.places.iter().any(|place| &place.location == here)
            && !app
                .book
                .pairs
                .iter()
                .any(|pair| current_pair.as_ref().is_some_and(|p| pair.same(p))))
        .then(|| super::pane::leaf_name(here));
        let mut go = None;
        for place in &cx.view.places {
            if place.root
                && let Some(name) = elsewhere.take()
            {
                let entry = Entry {
                    icon: Icon::Folder,
                    label: &name,
                    current: true,
                    connected: false,
                    quiet: false,
                };
                let area = take(ui, metric::ROW);
                if entry.show(ui, area).clicked() {
                    go = Some(here.clone());
                }
            }
            let entry = Entry {
                icon: place.icon,
                label: place.name,
                current: &place.location == here,
                connected: false,
                quiet: false,
            };
            let area = take(ui, metric::ROW);
            if entry.show(ui, area).clicked() {
                go = Some(place.location.clone());
            }
        }
        if let Some(location) = go {
            cx.emit(Action::Focus(Side::Local));
            cx.emit(Action::Navigate(Side::Local, location));
        }

        // Air, not a rule, sets the two groups apart.
        take(ui, 10.);
        let title = take(ui, metric::SECTION);
        if !app.book.pairs.is_empty() {
            row::caption(ui, title, "Folder pairs");
            if app.linked.is_some()
                && row::caption_action(ui, title, "Linked")
                    .on_hover_text("Stop browsing these folders together")
                    .clicked()
            {
                cx.emit(Action::ToggleLink);
            }
            for (i, pair) in app.book.pairs.iter().enumerate() {
                let item = Entry {
                    label: &pair.name,
                    icon: Icon::Bookmark,
                    current: current_pair.as_ref().is_some_and(|p| pair.same(p)),
                    connected: false,
                    quiet: false,
                };
                let area = take(ui, metric::ROW);
                let response = ui
                    .push_id(("pair", i), |ui| item.show(ui, area))
                    .inner
                    .on_hover_text(format!("{}  ↔  {}", pair.local.display(), pair.label()));
                if response.clicked() {
                    cx.emit(Action::OpenPair(pair.clone(), true));
                }
                response.context_menu(|ui| {
                    if crate::ui::widgets::menu::item(ui, Icon::Close, "Remove pair", "") {
                        cx.emit(Action::Forget(pair.clone()));
                        ui.close();
                    }
                });
            }
            take(ui, 10.);
        }
        let title = if app.book.pairs.is_empty() {
            title
        } else {
            take(ui, metric::SECTION)
        };
        row::caption(ui, title, "Hosts");
        let unlisted = !app.hosts.iter().any(|h| h.alias == app.target);
        let others = app
            .pool
            .keys()
            .filter(|h| **h != app.target && !app.hosts.iter().any(|a| &a.alias == *h));
        let names = unlisted
            .then_some(&app.target)
            .into_iter()
            .chain(others)
            .chain(app.hosts.iter().map(|h| &h.alias));
        for name in names {
            let area = take(ui, metric::ROW);
            let connected = *name == app.target;
            let entry = Entry {
                icon: Icon::Host,
                label: name,
                current: connected,
                connected,
                quiet: false,
            };
            let response = entry.show(ui, area);
            if connected {
                let eject = Rect::from_center_size(
                    area.right_center() - vec2(14., 0.),
                    Vec2::splat(metric::CONTROL - 4.),
                );
                if IconButton::new(Icon::Eject, "Disconnect")
                    .on_side()
                    .show(ui, eject)
                    .clicked()
                {
                    cx.emit(Action::Disconnect);
                } else if response.clicked() {
                    cx.emit(Action::Focus(Side::Remote));
                    cx.emit(Action::Navigate(Side::Remote, app.remote.home.clone()));
                }
            } else if response.clicked() {
                cx.emit(Action::Connect(name.clone()));
            }
        }
        let other = Entry {
            icon: Icon::Plus,
            label: "Connect…",
            current: false,
            connected: false,
            quiet: true,
        };
        let area = take(ui, metric::ROW);
        if other.show(ui, area).clicked() {
            cx.emit(Action::ChooseHost);
        }
    });
}

/// The view options menu, opened from a control elsewhere.
pub fn options(opener: &Response, cx: &mut Cx) {
    crate::ui::widgets::menu::popup(opener).show(|ui| super::settings::view(ui, cx));
}
