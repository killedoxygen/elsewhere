//! Design tokens: colour, size and type. Nothing here draws.
use eframe::egui::*;

const fn rgb(n: u32) -> Color32 {
    Color32::from_rgb((n >> 16) as u8, (n >> 8) as u8, n as u8)
}

/// Every colour the interface uses, for one theme.
#[derive(Clone, Copy)]
pub struct Palette {
    /// The sidebar and anything else that stands beside the content.
    pub side: Color32,
    /// The content itself: both panes and the welcome page.
    pub surface: Color32,
    /// Menus, dialogs and toasts.
    pub raised: Color32,
    /// The rule between two regions.
    pub line: Color32,
    /// The edge of a field or a quiet button.
    pub line_strong: Color32,
    pub hover: Color32,
    pub hover_side: Color32,
    /// The place you are in, and filled chips.
    pub pill: Color32,
    pub ink: Color32,
    pub ink_2: Color32,
    pub ink_3: Color32,
    pub ink_4: Color32,
    /// Cobalt as text or glyph: a file that is chosen or moving.
    pub accent: Color32,
    /// Cobalt as a fill behind white.
    pub accent_fill: Color32,
    pub selected: Color32,
    pub selected_idle: Color32,
    pub track: Color32,
    pub ok: Color32,
    pub danger: Color32,
    /// What sits on a danger fill.
    pub on_danger: Color32,
}

impl Palette {
    pub fn get(ui: &Ui) -> Self {
        Self::of(ui.visuals().dark_mode)
    }

    pub const fn of(dark: bool) -> Self {
        if dark {
            Self {
                side: rgb(0x161617),
                surface: rgb(0x1b1b1d),
                raised: rgb(0x252527),
                line: rgb(0x28282b),
                line_strong: rgb(0x3a3a3e),
                hover: rgb(0x242426),
                hover_side: rgb(0x1f1f21),
                pill: rgb(0x2a2a2d),
                ink: rgb(0xededef),
                ink_2: rgb(0xadadb3),
                ink_3: rgb(0x8d8e95),
                ink_4: rgb(0x5b5c62),
                accent: rgb(0x8da4ff),
                accent_fill: rgb(0x4a68f2),
                selected: rgb(0x252e58),
                selected_idle: rgb(0x2a2a2d),
                track: rgb(0x3a3a3e),
                ok: rgb(0x4cc38a),
                danger: rgb(0xff7b72),
                on_danger: rgb(0x1b1b1d),
            }
        } else {
            Self {
                side: rgb(0xf7f7f8),
                surface: rgb(0xffffff),
                raised: rgb(0xffffff),
                line: rgb(0xeaeaec),
                line_strong: rgb(0xd9d9dd),
                hover: rgb(0xf2f2f4),
                hover_side: rgb(0xefeff1),
                pill: rgb(0xe9e9ec),
                ink: rgb(0x1b1b1e),
                ink_2: rgb(0x55565c),
                ink_3: rgb(0x6c6d74),
                ink_4: rgb(0xa8a9af),
                accent: rgb(0x2f54eb),
                accent_fill: rgb(0x2f54eb),
                selected: rgb(0xe7ecff),
                selected_idle: rgb(0xefeff1),
                track: rgb(0xdfdfe3),
                ok: rgb(0x18794e),
                danger: rgb(0xce2c31),
                on_danger: rgb(0xffffff),
            }
        }
    }
}

/// Sizes shared by more than one view, in points.
pub mod metric {
    /// One list row, everywhere: files, hosts, queue, menus.
    pub const ROW: f32 = 28.;
    /// The single toolbar above a pane, and the head of the sidebar.
    pub const TOOLBAR: f32 = 44.;
    /// The column captions under a toolbar.
    pub const CAPTIONS: f32 = 26.;
    /// A caption above a group in the sidebar.
    pub const SECTION: f32 = 28.;
    pub const SIDEBAR: f32 = 208.;
    /// A square control holding one glyph.
    pub const CONTROL: f32 = 28.;
    pub const RADIUS: u8 = 7;
    /// Rows stop this far from the edge of their region.
    pub const INSET: f32 = 6.;
    /// Below this width the sidebar steps aside.
    pub const SIDEBAR_FROM: f32 = 960.;
    /// Below this width the window shows one pane.
    pub const COMPACT_BELOW: f32 = 640.;
    /// Neither pane may be dragged narrower than this.
    pub const PANE_MIN: f32 = 320.;
    /// The Modified column is dropped from panes narrower than this.
    pub const MODIFIED_FROM: f32 = 440.;
}

/// The type scale. Inter at two weights, never monospace.
pub mod face {
    use eframe::egui::{FontFamily, FontId};

    pub const STRONG: &str = "semibold";

    pub fn regular(size: f32) -> FontId {
        FontId::proportional(size)
    }
    pub fn strong(size: f32) -> FontId {
        FontId::new(size, FontFamily::Name(STRONG.into()))
    }
    pub fn body() -> FontId {
        regular(13.)
    }
    pub fn body_strong() -> FontId {
        strong(13.)
    }
    /// Sizes, dates and other detail beside a name.
    pub fn detail() -> FontId {
        regular(12.)
    }
    /// Column and section captions.
    pub fn caption() -> FontId {
        regular(11.5)
    }
    pub fn heading() -> FontId {
        strong(13.5)
    }
    /// The one large line on the welcome page.
    pub fn title() -> FontId {
        strong(22.)
    }
    /// Text typed into the welcome field.
    pub fn prompt() -> FontId {
        regular(15.)
    }
}

/// Loads Inter and teaches egui's own widgets (menus, tooltips, text edits) the palette.
pub fn install(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    for (name, data) in [
        (
            "inter",
            include_bytes!("../../assets/Inter-420.ttf").as_slice(),
        ),
        (
            face::STRONG,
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
    let mut strong = proportional.clone();
    // No family may fall back to a monospace face.
    for family in fonts.families.values_mut() {
        *family = proportional.clone();
    }
    strong.insert(0, face::STRONG.into());
    fonts
        .families
        .insert(FontFamily::Name(face::STRONG.into()), strong);
    ctx.set_fonts(fonts);
    ctx.options_mut(|o| o.fallback_theme = Theme::Light);
    for theme in [Theme::Light, Theme::Dark] {
        let dark = theme == Theme::Dark;
        let p = Palette::of(dark);
        ctx.style_mut_of(theme, |s| {
            s.text_styles
                .values_mut()
                .for_each(|f| f.family = FontFamily::Proportional);
            s.text_styles.insert(TextStyle::Body, face::body());
            s.text_styles.insert(TextStyle::Button, face::body());
            s.visuals.window_fill = p.raised;
            s.visuals.window_stroke = Stroke::new(
                1.,
                if dark {
                    Color32::from_white_alpha(22)
                } else {
                    Color32::from_black_alpha(24)
                },
            );
            s.visuals.window_corner_radius = CornerRadius::same(12);
            s.visuals.menu_corner_radius = CornerRadius::same(10);
            s.visuals.popup_shadow = Shadow {
                offset: [0, 10],
                blur: 28,
                spread: 0,
                color: Color32::from_black_alpha(if dark { 130 } else { 36 }),
            };
            s.visuals.window_shadow = Shadow {
                offset: [0, 16],
                blur: 40,
                spread: 0,
                color: Color32::from_black_alpha(if dark { 150 } else { 44 }),
            };
            s.visuals.selection.bg_fill = if dark { rgb(0x34427a) } else { rgb(0xd6defe) };
            s.visuals.selection.stroke = Stroke::new(1., p.accent);
            s.visuals.override_text_color = Some(p.ink);
            s.spacing.menu_margin = Margin::same(5);
            // The separate OpenSSH prompt window uses egui's own buttons.
            s.spacing.button_padding = vec2(12., 7.);
            s.spacing.item_spacing = vec2(8., 6.);
        });
    }
}
