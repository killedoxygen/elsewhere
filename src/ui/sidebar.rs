use super::{App, style::*};
use crate::{
    files::Location,
    pane::{Nav, Side},
};
use eframe::egui::*;

pub(super) fn places() -> Vec<(&'static str, Icon, Location)> {
    let mut places = Vec::new();
    for (name, glyph, path) in [
        ("Home", ic::HOME, dirs::home_dir()),
        ("Desktop", ic::DESKTOP, dirs::desktop_dir()),
        ("Documents", ic::DOCUMENTS, dirs::document_dir()),
        ("Downloads", ic::DOWNLOADS, dirs::download_dir()),
        ("Pictures", ic::PICTURES, dirs::picture_dir()),
    ] {
        if let Some(path) = path
            && path.is_dir()
        {
            places.push((name, glyph, Location::Local(path)));
        }
    }
    #[cfg(unix)]
    places.push(("Filesystem", ic::DRIVE, Location::Local("/".into())));
    #[cfg(windows)]
    if let Some(path) =
        dirs::home_dir().and_then(|p| p.ancestors().last().map(std::path::Path::to_path_buf))
    {
        places.push(("System drive", ic::DRIVE, Location::Local(path)));
    }
    places
}

fn item(ui: &Ui, r: Rect, glyph: Icon, label: &str, active: bool, online: bool) -> bool {
    let c = Colors::new(ui);
    let response = ui
        .interact(r, ui.make_persistent_id((glyph, label)), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    if active || response.hovered() {
        ui.painter()
            .rect_filled(r, 6, if active { c.sidebar_selection } else { c.hover });
    }
    let ink = if online {
        c.accent
    } else if glyph == ic::PLUS {
        c.faint
    } else {
        c.text
    };
    icon(
        ui,
        r.left_center() + vec2(16., 0.),
        if online { ic::CHECK } else { glyph },
        if online { c.accent } else { c.muted },
    );
    let room = r.width() - 40.;
    clipped(
        ui,
        rect(r.left() + 32., r.top(), room, ROW),
        label,
        if active { strong(13.) } else { font(13.) },
        ink,
    );
    if response.hovered() && width(ui, label, font(13.)) > room {
        return response.on_hover_text(label).clicked();
    }
    response.clicked()
}

fn caption(ui: &Ui, r: Rect, label: &str) {
    text(
        ui,
        r.left_center() + vec2(8., 0.),
        label,
        strong(11.),
        Colors::new(ui).faint,
    );
}

impl App {
    pub(super) fn sidebar(&mut self, ui: &mut Ui, r: Rect) {
        let ui = &mut region(ui, r, "sidebar");
        if action(
            ui,
            rect(r.left() + 8., r.top() + 8., 28., 28.),
            ic::SIDEBAR,
            "Hide sidebar",
            true,
        )
        .clicked()
        {
            self.view.sidebar = Some(false);
        }
        self.transfer_toggle(ui, rect(r.right() - 117., r.top() + 8., 109., 28.));
        let content = Rect::from_min_max(
            r.left_top() + vec2(8., HEAD),
            r.right_bottom() - vec2(8., 8.),
        );
        let t = ui
            .ctx()
            .animate_bool_responsive(ui.make_persistent_id("transfers_open"), self.view.transfers);
        ui.multiply_opacity(0.6 + 0.4 * if self.view.transfers { t } else { 1. - t });
        if self.view.transfers {
            self.queue(ui, content);
        } else {
            self.shortcuts_list(ui, content);
        }
    }

    fn shortcuts_list(&mut self, ui: &mut Ui, content: Rect) {
        let mut area = region(ui, content, "places");
        area.spacing_mut().item_spacing.y = 0.;
        ScrollArea::vertical().show(&mut area, |ui| {
            let next = |ui: &mut Ui, h| ui.allocate_space(vec2(ui.available_width(), h)).1;
            let title = next(ui, COLS);
            caption(ui, title, "Here");
            let mut selected = None;
            let mut other = None;
            // Keep the open directory visible alongside the standard places.
            if !self
                .view
                .places
                .iter()
                .any(|(_, _, p)| self.local.path == *p)
                && let Location::Local(path) = &self.local.path
                && let Some(name) = path.file_name().and_then(|n| n.to_str())
            {
                other = Some(name);
            }
            for (name, glyph, path) in &self.view.places {
                if *glyph == ic::DRIVE {
                    if let Some(name) = other.take() {
                        let row = next(ui, ROW);
                        if item(ui, row, ic::FILES, name, true, false) {
                            selected = Some(self.local.path.clone());
                        }
                    }
                    next(ui, 10.);
                }
                let row = next(ui, ROW);
                if item(ui, row, *glyph, name, self.local.path == *path, false) {
                    selected = Some(path.clone());
                }
            }
            if let Some(path) = selected {
                self.active = Side::Local;
                self.navigate(Side::Local, Nav::Go, path);
            }
            next(ui, 18.);
            let title = next(ui, COLS);
            caption(ui, title, "Elsewhere");
            let current =
                !self.target.is_empty() && (self.connection.is_some() || self.connecting());
            let extra = current && !self.hosts.iter().any(|h| h.alias == self.target);
            let mut host_choice = None;
            for host in extra
                .then_some(&self.target)
                .into_iter()
                .chain(self.hosts.iter().map(|h| &h.alias))
            {
                let row = next(ui, ROW);
                let active = current && *host == self.target;
                if item(
                    ui,
                    row,
                    ic::HOST,
                    host,
                    active,
                    active && self.connection.is_some(),
                ) {
                    host_choice = Some(host.clone());
                }
            }
            let row = next(ui, ROW);
            if item(ui, row, ic::PLUS, "Connect…", false, false) {
                self.open_connect();
            }
            if let Some(host) = host_choice {
                if host == self.target && self.connection.is_some() {
                    self.active = Side::Remote;
                    self.navigate(Side::Remote, Nav::Go, self.remote.home.clone());
                } else {
                    self.connect(host);
                }
            }
        });
    }
    pub(super) fn preferences(&mut self, settings: &Response) {
        Popup::menu(settings).gap(6.).show(|ui| self.view_menu(ui));
    }
    pub(super) fn view_menu(&mut self, ui: &mut Ui) {
        ui.set_width(204.);
        ui.spacing_mut().item_spacing.y = 1.;
        self.appearance(ui);
        menu_gap(ui);
        if menu_item(
            ui,
            ic::EYE,
            if self.show_hidden {
                "Hide hidden files"
            } else {
                "Show hidden files"
            },
        ) {
            self.toggle_hidden();
            ui.close();
        }
        if menu_row(
            ui,
            ic::SLIDERS,
            "Reduce motion",
            None,
            self.view.preferences.reduce_motion,
        )
        .clicked()
        {
            let prefs = &mut self.view.preferences;
            prefs.reduce_motion = !prefs.reduce_motion;
            prefs.apply_motion(ui.ctx());
            prefs.save();
            ui.close();
        }
        if menu_item(ui, ic::REFRESH, "Reload SSH hosts") {
            self.reload_hosts();
            ui.close();
        }
    }
    /// Three choices that fit on one line are a switch, not a list.
    pub(super) fn appearance(&mut self, ui: &mut Ui) {
        let c = Colors::new(ui);
        menu_caption(ui, "Appearance");
        let (track, _) = ui.allocate_exact_size(vec2(ui.available_width(), 32.), Sense::hover());
        ui.painter().rect_filled(track, 9, c.recess);
        let each = (track.width() - 4.) / 3.;
        let current = ui.ctx().options(|o| o.theme_preference);
        for (i, (label, theme)) in [
            ("System", ThemePreference::System),
            ("Light", ThemePreference::Light),
            ("Dark", ThemePreference::Dark),
        ]
        .into_iter()
        .enumerate()
        {
            let seg = rect(
                track.left() + 2. + each * i as f32,
                track.top() + 2.,
                each,
                28.,
            );
            let resp = ui
                .interact(seg, ui.make_persistent_id(("theme", label)), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            let active = current == theme;
            if active {
                raised(ui, seg, 7);
            }
            ui.painter().text(
                seg.center(),
                Align2::CENTER_CENTER,
                label,
                if active { strong(12.5) } else { font(12.5) },
                if active || resp.hovered() {
                    c.text
                } else {
                    c.muted
                },
            );
            if resp.clicked() {
                ui.ctx().set_theme(theme);
            }
        }
    }
}
