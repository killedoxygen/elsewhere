use crate::files::Kind;
use eframe::egui::*;

#[derive(Clone, Copy)]
pub struct Colors {
    pub frame: Color32,
    pub surface: Color32,
    pub border: Color32,
    pub recess: Color32,
    pub track: Color32,
    pub sidebar_selection: Color32,
    pub subdued: Color32,
    pub folder_back: Color32,
    pub folder_face: Color32,
    pub hover: Color32,
    pub raised: Color32,
    pub raised_line: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub faint: Color32,
    pub accent: Color32,
    pub send: Color32,
    pub selected: Color32,
    pub idle: Color32,
    pub ink: Color32,
    pub on_ink: Color32,
    pub green: Color32,
    pub red: Color32,
}

pub const fn rgb(n: u32) -> Color32 {
    Color32::from_rgb((n >> 16) as u8, (n >> 8) as u8, n as u8)
}

impl Colors {
    pub fn new(ui: &Ui) -> Self {
        Self::of(ui.visuals().dark_mode)
    }
    pub fn of(dark: bool) -> Self {
        if dark {
            Self {
                frame: rgb(0x17181b),
                surface: rgb(0x1c1d21),
                border: rgb(0x33353c),
                recess: rgb(0x25272c),
                track: rgb(0x33353c),
                sidebar_selection: rgb(0x282a30),
                subdued: rgb(0x5a5d66),
                folder_back: rgb(0x525fc4),
                folder_face: rgb(0x6f7bdd),
                hover: rgb(0x25272c),
                raised: rgb(0x26282d),
                raised_line: rgb(0x3b3e46),
                text: rgb(0xecedef),
                muted: rgb(0xa8abb3),
                faint: rgb(0x8b8e97),
                accent: rgb(0x9aa5ff),
                send: rgb(0x5464ee),
                selected: rgb(0x2a3062),
                idle: rgb(0x2a2c32),
                ink: rgb(0x5464ee),
                on_ink: Color32::WHITE,
                green: rgb(0x4cc38a),
                red: rgb(0xf0736a),
            }
        } else {
            Self {
                frame: rgb(0xf4f4f2),
                surface: rgb(0xfcfcfb),
                border: rgb(0xddded9),
                recess: rgb(0xefefec),
                track: rgb(0xdededa),
                sidebar_selection: rgb(0xe6e6e2),
                subdued: rgb(0xa9abb2),
                folder_back: rgb(0x7c89e6),
                folder_face: rgb(0xa3adf2),
                hover: rgb(0xefefec),
                raised: rgb(0xffffff),
                raised_line: rgb(0xd0d0cb),
                text: rgb(0x1b1c1f),
                muted: rgb(0x55575f),
                faint: rgb(0x696b74),
                accent: rgb(0x2f43d6),
                send: rgb(0x2f43d6),
                selected: rgb(0xe1e5fc),
                idle: rgb(0xe8e8e5),
                ink: rgb(0x2f43d6),
                on_ink: rgb(0xffffff),
                green: rgb(0x17794c),
                red: rgb(0xc2362c),
            }
        }
    }
}

/// A cell on the glyph sheet drawn in assets/icons.svg.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Icon(u8, u8);

/// Line glyphs are white on the sheet and take whatever ink they are given.
pub mod ic {
    use super::Icon;
    pub const SIDEBAR: Icon = Icon(0, 0);
    pub const FILES: Icon = Icon(1, 0);
    pub const TRANSFERS: Icon = Icon(2, 0);
    pub const HOME: Icon = Icon(3, 0);
    pub const DESKTOP: Icon = Icon(4, 0);
    pub const DOWNLOADS: Icon = Icon(5, 0);
    pub const DOCUMENTS: Icon = Icon(6, 0);
    pub const PICTURES: Icon = Icon(7, 0);
    pub const DRIVE: Icon = Icon(8, 0);
    pub const HOST: Icon = Icon(9, 0);
    pub const PLUS: Icon = Icon(10, 0);
    pub const SLIDERS: Icon = Icon(11, 0);
    pub const LEFT: Icon = Icon(2, 1);
    pub const RIGHT: Icon = Icon(3, 1);
    pub const UP: Icon = Icon(4, 1);
    pub const REFRESH: Icon = Icon(5, 1);
    pub const SEARCH: Icon = Icon(6, 1);
    pub const FOLDER_PLUS: Icon = Icon(7, 1);
    pub const MORE: Icon = Icon(8, 1);
    pub const CLOSE: Icon = Icon(9, 1);
    pub const CHECK: Icon = Icon(10, 1);
    pub const ARROW_RIGHT: Icon = Icon(11, 1);
    pub const ARROW_LEFT: Icon = Icon(0, 2);
    pub const SWAP: Icon = Icon(1, 2);
    pub const LAPTOP: Icon = Icon(2, 2);
    pub const OPEN: Icon = Icon(3, 2);
    pub const WARNING: Icon = Icon(4, 2);
    pub const SORT_UP: Icon = Icon(5, 2);
    pub const SORT_DOWN: Icon = Icon(6, 2);
    pub const EYE: Icon = Icon(8, 2);
    pub const COPY: Icon = Icon(9, 2);
    pub const RENAME: Icon = Icon(10, 2);
    pub const TRASH: Icon = Icon(11, 2);
    pub const GO_TO: Icon = Icon(0, 3);
    pub const EJECT: Icon = Icon(1, 3);
    pub const FOLDER_BACK: Icon = Icon(4, 3);

    // Objects keep their own colours.
    pub const FOLDER: Icon = Icon(0, 4);
    pub const FILE: Icon = Icon(1, 4);
    pub const TEXT: Icon = Icon(2, 4);
    pub const CODE: Icon = Icon(3, 4);
    pub const PDF: Icon = Icon(4, 4);
    pub const IMAGE: Icon = Icon(5, 4);
    pub const VIDEO: Icon = Icon(6, 4);
    pub const AUDIO: Icon = Icon(7, 4);
    pub const ARCHIVE: Icon = Icon(8, 4);
    pub const SHEET: Icon = Icon(9, 4);
    pub const LINK: Icon = Icon(10, 4);
    pub const SPECIAL: Icon = Icon(11, 4);
}

const CELL: f32 = 24.;
const SHEET_COLUMNS: f32 = 12.;
const SHEET_ROWS: f32 = 5.;

// Keep only the resolutions the current display has requested in GPU memory.
fn sheet(ctx: &Context, scale: f32) -> TextureHandle {
    let (level, png): (u8, &[u8]) = if scale <= 1.01 {
        (0, include_bytes!("../../assets/icons.png"))
    } else if scale <= 1.26 {
        (1, include_bytes!("../../assets/icons@1.25x.png"))
    } else if scale <= 1.51 {
        (2, include_bytes!("../../assets/icons@1.5x.png"))
    } else {
        (3, include_bytes!("../../assets/icons@2x.png"))
    };
    let id = Id::unique("glyph sheets").with(level);
    if let Some(texture) = ctx.data(|d| d.get_temp::<TextureHandle>(id)) {
        return texture;
    }
    let image = eframe::icon_data::from_png_bytes(png).expect("bundled glyphs");
    let texture = ctx.load_texture(
        format!("glyphs-{level}"),
        ColorImage::from_rgba_unmultiplied(
            [image.width as usize, image.height as usize],
            &image.rgba,
        ),
        TextureOptions::LINEAR,
    );
    ctx.data_mut(|d| d.insert_temp(id, texture.clone()));
    texture
}

fn sprite(ui: &Ui, at: Pos2, glyph: Icon, tint: Color32, scale: f32) {
    let ppp = ui.ctx().pixels_per_point();
    let sheet = sheet(ui.ctx(), ppp * scale);
    let side = CELL * scale;
    // Whole pixels keep the one-to-one sheet crisp.
    let min = ((at.to_vec2() - Vec2::splat(side / 2.)) * ppp).round() / ppp;
    let uv = Rect::from_min_size(
        pos2(
            f32::from(glyph.0) / SHEET_COLUMNS,
            f32::from(glyph.1) / SHEET_ROWS,
        ),
        vec2(1. / SHEET_COLUMNS, 1. / SHEET_ROWS),
    );
    ui.painter().image(
        sheet.id(),
        Rect::from_min_size(min.to_pos2(), Vec2::splat(side)),
        uv,
        tint,
    );
}
pub fn icon(ui: &Ui, at: Pos2, glyph: Icon, color: Color32) {
    sprite(ui, at, glyph, color, 1.);
}
pub fn icon_large(ui: &Ui, at: Pos2, glyph: Icon, color: Color32) {
    sprite(ui, at, glyph, color, 2.);
}
pub fn object(ui: &Ui, at: Pos2, glyph: Icon, opacity: f32) {
    let c = Colors::new(ui);
    let tone = if glyph == ic::FOLDER {
        sprite(
            ui,
            at,
            ic::FOLDER_BACK,
            c.folder_back.gamma_multiply(opacity),
            1.,
        );
        c.folder_face
    } else {
        c.faint
    };
    sprite(ui, at, glyph, tone.gamma_multiply(opacity), 1.);
}

pub fn file_glyph(name: &str, kind: Kind) -> Icon {
    match kind {
        Kind::Folder => return ic::FOLDER,
        Kind::Link => return ic::LINK,
        Kind::File => (),
        _ => return ic::SPECIAL,
    }
    let ext = name
        .rsplit_once('.')
        .map(|(_, x)| x.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "jpg" | "png" | "gif" | "webp" | "jpeg" | "heic" | "svg" | "avif" => ic::IMAGE,
        "mp4" | "mov" | "mkv" => ic::VIDEO,
        "mp3" | "aac" | "flac" | "wav" => ic::AUDIO,
        "sh" | "py" | "js" | "ts" | "go" | "cpp" | "rs" | "toml" | "html" | "json" | "yaml"
        | "yml" | "css" => ic::CODE,
        "zip" | "tar" | "gz" | "xz" | "7z" | "bz2" => ic::ARCHIVE,
        "pdf" => ic::PDF,
        "csv" | "xls" | "xlsx" => ic::SHEET,
        "log" | "txt" | "md" | "docx" | "rtf" => ic::TEXT,
        _ => ic::FILE,
    }
}

pub fn font(size: f32) -> FontId {
    FontId::proportional(size)
}
pub fn strong(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}
pub fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(w, h))
}
pub fn text(ui: &Ui, pos: Pos2, s: impl ToString, font: FontId, color: Color32) -> Rect {
    ui.painter().text(pos, Align2::LEFT_CENTER, s, font, color)
}
pub fn width(ui: &Ui, s: &str, font: FontId) -> f32 {
    ui.painter()
        .layout_no_wrap(s.to_owned(), font, Color32::PLACEHOLDER)
        .size()
        .x
}
pub fn clipped(ui: &Ui, r: Rect, s: &str, font: FontId, color: Color32) {
    if r.width() < 4. {
        return;
    }
    let mut job = text::LayoutJob::simple_singleline(s.replace(['\n', '\r'], " "), font, color);
    job.wrap.max_width = r.width();
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let galley = ui.painter().layout_job(job);
    let at = r.left_center() - vec2(0., galley.size().y / 2.);
    ui.painter().with_clip_rect(r).galley(at, galley, color);
}
pub fn line(ui: &Ui, a: Pos2, b: Pos2, color: Color32) {
    // Put the entire rule inside the clip rectangle, even at a pane edge.
    let px = 1. / ui.ctx().pixels_per_point();
    let mut bounds = Rect::from_two_pos(a, b);
    if a.x == b.x {
        bounds.min.x -= px;
    } else {
        bounds.min.y -= px;
    }
    ui.painter().rect_filled(bounds, 0, color);
}

pub const HEAD: f32 = 44.;
pub const COLS: f32 = 24.;
pub const RAIL: f32 = 196.;
pub const FOOT: f32 = 32.;
pub const ROW: f32 = 28.;

pub fn boundary(ui: &Ui, r: Rect) {
    line(
        ui,
        r.left_bottom(),
        r.right_bottom(),
        Colors::new(ui).border,
    );
}

/// A floating surface for toasts and badges.
pub fn lifted(ui: &Ui, r: Rect, radius: u8) {
    let visuals = ui.visuals();
    ui.painter().add(visuals.popup_shadow.as_shape(r, radius));
    ui.painter().rect(
        r,
        radius,
        visuals.window_fill,
        visuals.window_stroke,
        StrokeKind::Inside,
    );
}
pub fn focus_ring(ui: &Ui, r: Rect, radius: u8, focused: bool) {
    if focused {
        ui.painter()
            .rect_stroke(r, radius, (1.5, Colors::new(ui).accent), StrokeKind::Inside);
    }
}
/// The raised half of a switch, or the place you are in.
pub fn raised(ui: &Ui, r: Rect, radius: u8) {
    let c = Colors::new(ui);
    if !ui.visuals().dark_mode {
        ui.painter().add(
            Shadow {
                offset: [0, 1],
                blur: 2,
                spread: 0,
                color: Color32::from_black_alpha(12),
            }
            .as_shape(r, radius),
        );
    }
    ui.painter()
        .rect(r, radius, c.raised, (1., c.raised_line), StrokeKind::Inside);
}

pub fn region(ui: &mut Ui, r: Rect, salt: impl AsIdSalt) -> Ui {
    let mut child = ui.new_child(UiBuilder::new().id_salt(salt).max_rect(r));
    child.set_clip_rect(r.intersect(ui.clip_rect()));
    child
}
pub fn action(ui: &Ui, r: Rect, glyph: Icon, label: &str, enabled: bool) -> Response {
    let c = Colors::new(ui);
    let id = ui.make_persistent_id((glyph, label));
    let resp = ui.interact(
        r,
        id,
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let active = enabled && (resp.hovered() || resp.has_focus());
    if active {
        ui.painter().rect_filled(r, 6, c.hover);
    }
    icon(
        ui,
        r.center(),
        glyph,
        if !enabled {
            c.subdued
        } else if active {
            c.text
        } else {
            c.muted
        },
    );
    if enabled {
        resp.on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(label.to_owned())
    } else {
        resp
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Tone {
    Ink,
    Quiet,
    Danger,
}
pub fn pill(ui: &Ui, r: Rect, label: &str, tone: Tone) -> Response {
    let c = Colors::new(ui);
    let resp = ui
        .interact(r, ui.make_persistent_id(label), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let hover = resp.hovered() || resp.has_focus();
    let (fill, ink) = match tone {
        Tone::Ink => (c.ink, c.on_ink),
        Tone::Danger => (c.red, c.on_ink),
        Tone::Quiet => (c.surface, c.text),
    };
    ui.painter().rect_filled(r, 7, fill);
    if tone == Tone::Quiet {
        ui.painter()
            .rect_stroke(r, 7, (1., c.raised_line), StrokeKind::Inside);
        if hover {
            ui.painter().rect_filled(r, 7, c.hover);
        }
    } else if hover {
        ui.painter()
            .rect_filled(r, 9, c.on_ink.gamma_multiply(0.14));
    }
    ui.painter()
        .text(r.center(), Align2::CENTER_CENTER, label, strong(13.), ink);
    resp
}

pub fn menu_caption(ui: &mut Ui, label: &str) {
    let c = Colors::new(ui);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 26.), Sense::hover());
    text(
        ui,
        r.left_center() + vec2(8., 0.),
        label,
        font(12.),
        c.faint,
    );
}
/// Groups in a menu are set apart by air, never by a rule.
pub fn menu_gap(ui: &mut Ui) {
    ui.add_space(6.);
}
pub fn menu_row(
    ui: &mut Ui,
    glyph: Icon,
    label: &str,
    ink: Option<Color32>,
    checked: bool,
) -> Response {
    let c = Colors::new(ui);
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 28.), Sense::click());
    if resp.hovered() || resp.has_focus() {
        ui.painter().rect_filled(r, 7, c.hover);
    }
    icon(
        ui,
        r.left_center() + vec2(18., 0.),
        glyph,
        ink.unwrap_or(c.muted),
    );
    clipped(
        ui,
        Rect::from_min_max(
            r.left_top() + vec2(38., 0.),
            r.right_bottom() - vec2(if checked { 34. } else { 10. }, 0.),
        ),
        label,
        font(13.),
        ink.unwrap_or(c.text),
    );
    if checked {
        icon(ui, r.right_center() - vec2(18., 0.), ic::CHECK, c.accent);
    }
    resp.on_hover_cursor(CursorIcon::PointingHand)
}
pub fn menu_item(ui: &mut Ui, glyph: Icon, label: &str) -> bool {
    menu_row(ui, glyph, label, None, false).clicked()
}

pub fn human_bytes(n: u64) -> String {
    if n < 1024 {
        return format!("{n} B");
    }
    let mut amount = n as f64;
    let mut unit = "B";
    for u in ["KB", "MB", "GB", "TB", "PB", "EB"] {
        amount /= 1024.;
        unit = u;
        if amount < 1024. {
            break;
        }
    }
    if amount >= 10. || amount.fract() == 0. {
        format!("{amount:.0} {unit}")
    } else {
        format!("{amount:.1} {unit}")
    }
}

pub fn date(value: Option<std::time::SystemTime>) -> String {
    use chrono::{DateTime, Datelike, Local};
    let Some(value) = value else {
        return "—".into();
    };
    let when = DateTime::<Local>::from(value);
    let today = Local::now().date_naive();
    let format = match (today - when.date_naive()).num_days() {
        0 => "Today %H:%M",
        1 => "Yesterday %H:%M",
        _ if today.year() == when.year() => "%b %-d",
        _ => "%b %-d, %Y",
    };
    when.format(format).to_string()
}
