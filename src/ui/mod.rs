mod browser;
mod connect;
mod sidebar;
use crate::{files::Location, tailscale::Devices};
use style::*;
mod dialogs;
mod list;
mod preferences;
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
    pub connect_started: Option<Instant>,
    pub preferences: preferences::Preferences,
    picker: connect::Picker,
    opened: [Option<Instant>; 2],
    split: Option<f32>,
}
impl View {
    pub fn new(ctx: &Context) -> Self {
        let preferences = preferences::Preferences::load();
        preferences.apply_motion(ctx);
        Self {
            preferences,
            places: sidebar::places(),
            ..Default::default()
        }
    }
    fn heading_height(&self) -> f32 {
        if self.compact { STRIP } else { HEAD }
    }

    pub fn folder_opened(&mut self, side: Side) {
        self.opened[side as usize] = Some(Instant::now());
    }

    pub fn reset_connection(&mut self) {
        self.connect_started = None;
        if matches!(self.dialog, Some(Dialog::Connect)) {
            self.dialog = None;
        }
        self.picker.reset_query();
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

// Animate only on entry. The final frame stops requesting redraws.
fn reveal(ui: &Ui, age: f32) -> f32 {
    let duration = ui.style().animation_time;
    if age >= duration {
        1.
    } else {
        ui.ctx().request_repaint();
        emath::easing::cubic_out(age / duration)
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
        let t = ui.ctx().animate_bool_responsive(
            ui.make_persistent_id("active_tab"),
            self.active == Side::Remote,
        );
        raised(
            ui,
            rect(x + 82. * t, track.top() + 2., 80. + (far - 80.) * t, 24.),
            6,
        );
        for side in [Side::Local, Side::Remote] {
            let local = side == Side::Local;
            let seg = rect(x, track.top() + 2., if local { 80. } else { far }, 24.);
            let active = side == self.active;
            let resp = ui
                .interact(seg, ui.make_persistent_id(("tab", side)), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            let ink = if active || resp.hovered() {
                c.text
            } else {
                c.muted
            };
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
        }
    }

    fn status(&mut self, ui: &Ui, r: Rect) {
        let c = Colors::new(ui);
        line(ui, r.left_top(), r.right_top(), c.border);
        let pane = self.pane(self.active);
        let total = pane.visible.len();
        let n = pane.selected.len();
        let label = if self.active == Side::Remote && self.connection.is_none() {
            if self.connecting() {
                format!("Connecting to {}", self.target)
            } else if self.view.picker.tailnet {
                match &self.devices {
                    Devices::Ready(list) if list.len() == 1 => "1 device".to_owned(),
                    Devices::Ready(list) => format!("{} devices", list.len()),
                    _ => "Tailscale".to_owned(),
                }
            } else {
                match self.hosts.len() {
                    1 => "1 host".to_owned(),
                    n => format!("{n} hosts"),
                }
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
        let armed = ui
            .ctx()
            .animate_bool_responsive(hit.id.with("enabled"), enabled);
        let hover = ui
            .ctx()
            .animate_bool_responsive(hit.id.with("hover"), enabled && hit.hovered());
        let pressing = ui.ctx().animate_bool_responsive(
            hit.id.with("press"),
            enabled && hit.is_pointer_button_down_on(),
        );
        let radius = if self.view.preferences.reduce_motion {
            14.
        } else {
            14. + hover - 2. * pressing
        };
        let face = c
            .surface
            .lerp_to_gamma(c.send, armed)
            .lerp_to_gamma(Color32::WHITE, 0.10 * hover);
        ui.painter().circle(
            at,
            radius,
            face,
            Stroke::new(1., c.raised_line.gamma_multiply(1. - armed)),
        );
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
            c.faint.lerp_to_gamma(Color32::WHITE, armed),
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
        let (label, age) = if let Some((s, t)) = &self.view.notice
            && t.elapsed().as_secs() < 8
        {
            (s.clone(), t.elapsed().as_secs_f32())
        } else {
            return;
        };
        let width = (area.width() - 32.).min(520.);
        let mut layer = region(ui, area, "notice");
        let ui = &mut layer;
        let appear = reveal(ui, age);
        ui.multiply_opacity(appear);
        let r = Rect::from_center_size(
            area.center_bottom() - vec2(0., 30. + 6. * appear),
            vec2(width, 36.),
        );
        lifted(ui, r, 9);
        let left = r.left() + 16.;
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
            self.view.notice = None;
        }
    }
}
