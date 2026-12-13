mod browser;
mod connect;
mod sidebar;
use crate::files::Location;
use style::*;
mod dialogs;
mod list;
mod queue;
mod style;

use crate::{app::App, files::Kind, pane::Side};
use eframe::egui::{self, *};
use std::time::Instant;

pub fn fonts(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    for (name, data) in [
        (
            "inter",
            include_bytes!("../../assets/Inter-420.ttf").as_slice(),
        ),
        (
            "semibold",
            include_bytes!("../../assets/Inter-590.ttf").as_slice(),
        ),
    ] {
        fonts
            .font_data
            .insert(name.into(), FontData::from_static(data).into());
    }
    let regular = fonts.families.get_mut(&FontFamily::Proportional).unwrap();
    regular.insert(0, "inter".into());
    let proportional = regular.clone();
    let mut bold = regular.clone();
    for families in fonts.families.values_mut() {
        *families = proportional.clone();
    }
    bold.insert(0, "semibold".into());
    fonts
        .families
        .insert(FontFamily::Name("semibold".into()), bold);
    ctx.set_fonts(fonts);
    ctx.options_mut(|o| o.fallback_theme = Theme::Light);
    for theme in [Theme::Light, Theme::Dark] {
        ctx.style_mut_of(theme, |s| {
            s.text_styles
                .values_mut()
                .for_each(|f| f.family = FontFamily::Proportional);
            let dark = theme == Theme::Dark;
            let c = Colors::of(dark);
            // Menus, tooltips and dialogs share one lifted surface.
            s.visuals.window_fill = if dark { c.raised } else { c.surface };
            s.visuals.window_stroke = Stroke::new(1., c.raised_line);
            s.visuals.window_corner_radius = CornerRadius::same(10);
            s.visuals.menu_corner_radius = CornerRadius::same(9);
            s.visuals.popup_shadow = Shadow {
                offset: [0, 8],
                blur: 24,
                spread: 0,
                color: Color32::from_black_alpha(if dark { 120 } else { 34 }),
            };
            s.visuals.window_shadow = Shadow {
                offset: [0, 16],
                blur: 40,
                spread: 0,
                color: Color32::from_black_alpha(if dark { 140 } else { 44 }),
            };
            s.visuals.selection.bg_fill = if dark { rgb(0x2a3062) } else { rgb(0xe1e5fc) };
            s.visuals.selection.stroke = Stroke::new(1., c.accent);
            s.visuals.widgets.hovered.bg_stroke = s.visuals.window_stroke;
            s.visuals.widgets.hovered.weak_bg_fill = c.recess;
            s.visuals.override_text_color = Some(c.text);
            s.spacing.menu_margin = Margin::same(5);
            s.spacing.button_padding = vec2(12., 7.);
            s.spacing.item_spacing = vec2(8., 6.);
            s.text_styles
                .insert(TextStyle::Body, FontId::proportional(13.5));
            s.text_styles
                .insert(TextStyle::Button, FontId::proportional(13.5));
        });
    }
}

#[derive(Clone)]
enum Dialog {
    Connect,
    GoTo(Side),
    Rename(Side, String),
    NewFolder(Side),
    Delete(Side, String, Kind),
    Quit,
}

#[derive(Default)]
pub struct View {
    pub notice: Option<(String, Instant)>,
    pub connection_error: Option<String>,
    pub transfers: bool,
    places: Vec<(&'static str, Icon, Location)>,
    seam: Pos2,
    drag: Option<Side>,
    dialog: Option<Dialog>,
    focus: bool,
    search: Option<Side>,
    value: String,
    quitting: bool,
    sidebar: Option<bool>,
    sidebar_visible: bool,
    compact: bool,
    pub address: String,
    split: Option<f32>,
}
impl View {
    pub fn new() -> Self {
        Self {
            places: sidebar::places(),
            ..Default::default()
        }
    }
    fn heading_height(&self) -> f32 {
        if self.compact { STRIP } else { HEAD }
    }

    pub fn reset_connection(&mut self) {
        self.connection_error = None;
        self.address.clear();
        if self.search == Some(Side::Remote) {
            self.search = None;
        }
        self.drag = None;
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.update();
        if self.view.quitting && !self.busy() {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        if ctx.input(|i| i.viewport().close_requested()) && self.busy() {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            if !self.view.quitting {
                self.dialog(Dialog::Quit, String::new());
            }
        }
    }
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let c = Colors::new(ui);
        let bounds = ui.max_rect();
        ui.painter().rect_filled(bounds, 0, c.frame);
        self.shortcuts(&ctx);
        let connected = self.connection.is_some();
        let sidebar = self.view.sidebar.unwrap_or(true) && bounds.width() >= 960.;
        self.view.sidebar_visible = sidebar;
        self.view.compact = bounds.width() < 640.;
        let mut body = bounds.with_max_y(bounds.bottom() - FOOT);
        if sidebar {
            self.sidebar(ui, body.with_max_x(body.left() + RAIL));
            body.min.x += RAIL;
        }
        ui.painter().rect_filled(body, 0, c.surface);
        let mut local = body;
        let mut remote = body;
        if self.view.compact {
            body.min.y = bounds.top() + STRIP;
            local = body;
            remote = body;
            self.view.seam = pos2(bounds.right() - 25., bounds.top() + STRIP / 2.);
            self.tabs(ui, bounds);
        } else {
            let ratio = self.view.split.unwrap_or(0.5);
            let seam = body.left()
                + (body.width() * ratio)
                    .round()
                    .clamp(320., body.width() - 320.);
            local.max.x = seam;
            remote.min.x = seam;
            self.view.seam = pos2(seam, body.top() + HEAD / 2.);
        }
        if !self.view.compact || self.active == Side::Local {
            self.browser(ui, local, Side::Local);
        }
        if !self.view.compact || self.active == Side::Remote {
            if self.connection.is_some() {
                self.browser(ui, remote, Side::Remote);
            } else {
                self.host_picker(ui, remote);
            }
        }
        if !self.view.compact {
            // Widen the hit target without widening the divider.
            let grip = Rect::from_min_max(
                pos2(local.right() - 3., body.top() + HEAD),
                pos2(remote.left() + 3., body.bottom()),
            );
            let grab = ui
                .interact(
                    grip,
                    ui.make_persistent_id("divider"),
                    Sense::click_and_drag(),
                )
                .on_hover_cursor(CursorIcon::ResizeHorizontal);
            if grab.dragged()
                && let Some(p) = grab.interact_pointer_pos()
            {
                self.view.split = Some(((p.x - body.left()) / body.width()).clamp(0., 1.));
            }
            if grab.double_clicked() {
                self.view.split = None;
            }
            line(
                ui,
                remote.left_top(),
                remote.left_bottom(),
                if grab.dragged() || grab.hovered() {
                    c.accent
                } else {
                    c.border
                },
            );
        }
        if sidebar {
            line(ui, body.left_top(), body.left_bottom(), c.border);
        }
        self.status(ui, bounds.with_min_y(body.bottom()));
        if connected && self.connection.is_some() && !self.view.compact {
            self.drag_and_drop(ui, local, remote);
        } else if self.view.dialog.is_none() && ui.input(|i| !i.raw.dropped_files.is_empty()) {
            self.drop_paths(ui.input(|i| {
                i.raw
                    .dropped_files
                    .iter()
                    .map(|f| f.path().to_owned())
                    .collect()
            }));
        }
        self.send_button(ui, self.view.seam);
        self.messages(ui, body);
        self.show_dialog(&ctx);
    }
}

/// Height of the strip above the pane in a compact window.
const STRIP: f32 = 36.;

impl App {
    fn tabs(&mut self, ui: &Ui, bounds: Rect) {
        let c = Colors::new(ui);
        let y = bounds.top() + STRIP / 2.;
        let right = bounds.right();
        let connected = self.connection.is_some();
        let name = if connected {
            self.target.clone()
        } else {
            "Elsewhere".to_owned()
        };
        let room = right - bounds.left() - 8. - 150.;
        let far = (width(ui, &name, strong(13.)) + 46.)
            .min(room - 82.)
            .max(60.);
        let track = rect(bounds.left() + 8., y - 14., 80. + far + 6., 28.);
        ui.painter().rect_filled(track, 8, c.hover);
        let mut x = track.left() + 2.;
        for side in [Side::Local, Side::Remote] {
            let local = side == Side::Local;
            let seg = rect(x, track.top() + 2., if local { 80. } else { far }, 24.);
            let active = side == self.active;
            let resp = ui
                .interact(seg, ui.make_persistent_id(("tab", side)), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            if active {
                raised(ui, seg, 6);
            } else if resp.hovered() {
                ui.painter().rect_filled(seg, 9, c.hover);
            }
            let ink = if active { c.text } else { c.muted };
            let lead = seg.left_center() + vec2(18., 0.);
            if local {
                icon(ui, lead, ic::LAPTOP, ink);
            } else {
                icon(ui, lead, ic::HOST, ink);
            }
            clipped(
                ui,
                Rect::from_min_max(
                    seg.left_top() + vec2(35., 0.),
                    seg.right_bottom() - vec2(8., 0.),
                ),
                if local { "Here" } else { &name },
                if active { strong(13.) } else { font(13.) },
                ink,
            );
            if resp.clicked() {
                self.active = side;
            }
            x += seg.width() + 2.;
        }
        self.transfer_button(ui, rect(right - 140., y - 15., 30., 30.));
        if self.active == Side::Local || connected {
            if action(
                ui,
                rect(right - 108., y - 15., 30., 30.),
                ic::SEARCH,
                "Filter files",
                true,
            )
            .clicked()
            {
                self.open_search(self.active);
            }
            let menu = action(
                ui,
                rect(right - 76., y - 15., 30., 30.),
                ic::MORE,
                "Folder options",
                true,
            );
            Popup::menu(&menu)
                .gap(6.)
                .show(|ui| self.folder_menu(ui, self.active));
        } else if action(
            ui,
            rect(right - 76., y - 15., 30., 30.),
            ic::REFRESH,
            "Reload SSH hosts",
            true,
        )
        .clicked()
        {
            self.reload_hosts();
        }
    }

    fn status(&mut self, ui: &Ui, r: Rect) {
        let c = Colors::new(ui);
        line(ui, r.left_top(), r.right_top(), c.border);
        let pane = self.pane(self.active);
        let total = pane.visible.len();
        let n = pane.selected.len();
        let label = if self.active == Side::Remote && self.connection.is_none() {
            match self.hosts.len() {
                1 => "1 host".to_owned(),
                n => format!("{n} hosts"),
            }
        } else if n > 0 {
            let bytes = pane.selection().try_fold(0u64, |sum, e| {
                (e.kind == Kind::File).then(|| sum.saturating_add(e.size))
            });
            let detail = bytes
                .map(|v| format!("    {}", human_bytes(v)))
                .unwrap_or_default();
            format!("{n} of {total} selected{detail}")
        } else if total == 1 {
            "1 item".into()
        } else {
            format!("{total} items")
        };
        clipped(
            ui,
            rect(r.left() + 14., r.top(), r.width() - 60., r.height()),
            &label,
            font(12.),
            c.muted,
        );
        let settings = action(
            ui,
            rect(r.right() - 34., r.top() + 2., 28., 28.),
            ic::SLIDERS,
            "View options",
            true,
        );
        self.preferences(&settings);
    }

    /// The one control that lives between here and elsewhere.
    fn send_button(&mut self, ui: &Ui, at: Pos2) {
        let c = Colors::new(ui);
        let side = self.active;
        let enabled = self.connection.is_some() && !self.pane(side).selected.is_empty();
        let up = side == Side::Local;
        let hit = ui.interact(
            Rect::from_center_size(at, vec2(34., 34.)),
            ui.make_persistent_id("send"),
            Sense::click(),
        );
        ui.painter().circle(
            at,
            14.,
            if enabled { c.send } else { c.surface },
            if enabled {
                Stroke::NONE
            } else {
                Stroke::new(1., c.raised_line)
            },
        );
        if enabled && hit.hovered() {
            ui.painter()
                .circle_filled(at, 14., Color32::from_white_alpha(24));
        }
        icon(
            ui,
            at,
            if !enabled {
                ic::SWAP
            } else if up {
                ic::ARROW_RIGHT
            } else {
                ic::ARROW_LEFT
            },
            if enabled { Color32::WHITE } else { c.faint },
        );
        let tip = if !enabled {
            "Select files to transfer between panes"
        } else if up {
            "Upload selection"
        } else {
            "Download selection"
        };
        let hit = if enabled {
            hit.on_hover_cursor(CursorIcon::PointingHand)
        } else {
            hit
        };
        if hit.on_hover_text(tip).clicked() && enabled {
            self.enqueue(side);
        }
    }

    fn drag_and_drop(&mut self, ui: &Ui, local: Rect, remote: Rect) {
        if self.view.dialog.is_some() {
            self.view.drag = None;
            return;
        }
        let c = Colors::new(ui);
        let external = ui.input(|i| !i.raw.hovered_files.is_empty());
        let Some(side) = self.view.drag.or(external.then_some(Side::Local)) else {
            let paths = ui.input(|i| {
                i.raw
                    .dropped_files
                    .iter()
                    .map(|f| f.path().to_owned())
                    .collect::<Vec<_>>()
            });
            if !paths.is_empty() {
                self.drop_paths(paths);
            }
            return;
        };
        let target = if side == Side::Local { remote } else { local };
        let hovered = ui.input(|i| i.pointer.latest_pos().is_some_and(|p| target.contains(p)));
        if hovered || external {
            ui.painter()
                .rect_filled(target, 0, c.selected.gamma_multiply(0.6));
            ui.painter()
                .rect_stroke(target, 0, (1.5, c.accent), StrokeKind::Inside);
            let label = if side == Side::Local {
                "Drop to upload"
            } else {
                "Drop to download"
            };
            let badge = Rect::from_center_size(target.center(), vec2(164., 38.));
            ui.painter().rect_filled(badge, 11, c.send);
            ui.painter().text(
                badge.center(),
                Align2::CENTER_CENTER,
                label,
                strong(13.5),
                Color32::WHITE,
            );
        }
        if ui.input(|i| i.pointer.any_released() || !i.pointer.any_down()) {
            if hovered && self.view.drag.is_some() {
                self.enqueue(side);
            }
            self.view.drag = None;
        }
    }

    fn messages(&mut self, ui: &mut Ui, area: Rect) {
        let c = Colors::new(ui);
        let pending = self.connecting();
        let error = self.view.connection_error.is_some();
        let label = if pending {
            return;
        } else if let Some(error) = &self.view.connection_error {
            error.clone()
        } else if let Some((s, t)) = &self.view.notice
            && t.elapsed().as_secs() < 8
        {
            s.clone()
        } else {
            return;
        };
        let width = (area.width() - 32.).min(520.);
        let r = Rect::from_center_size(area.center_bottom() - vec2(0., 36.), vec2(width, 36.));
        lifted(ui, r, 9);
        let mut left = r.left() + 16.;
        if error {
            icon(ui, pos2(left + 8., r.center().y), ic::WARNING, c.red);
            left += 28.;
        }
        clipped(
            ui,
            Rect::from_min_max(pos2(left, r.top()), pos2(r.right() - 46., r.bottom())),
            &label,
            font(13.),
            c.text,
        );
        ui.interact(r, ui.make_persistent_id("message"), Sense::click())
            .on_hover_text(label);
        if action(
            ui,
            rect(r.right() - 34., r.top() + 4., ROW, ROW),
            ic::CLOSE,
            "Dismiss",
            true,
        )
        .clicked()
        {
            self.view.connection_error = None;
            self.view.notice = None;
        }
    }
}
