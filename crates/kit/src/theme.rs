//! Design tokens: colour, size and type. Nothing here draws.
use gpui::{Rgba, rgb};

/// Every colour the interface uses, for one theme.
#[derive(Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    /// The content itself: both panes and the welcome page.
    pub surface: Rgba,
    /// Menus, dialogs and toasts.
    pub raised: Rgba,
    /// The rule between two regions.
    pub line: Rgba,
    /// Recessed fields on a pane and inside a raised sheet.
    pub well: Rgba,
    pub field: Rgba,
    pub focus: Rgba,
    pub raised_hover: Rgba,
    pub hover: Rgba,
    pub hover_side: Rgba,
    /// The place you are in, and filled chips.
    pub pill: Rgba,
    pub ink: Rgba,
    pub ink_2: Rgba,
    pub ink_3: Rgba,
    pub ink_4: Rgba,
    /// Ember as text or glyph. Kept for what is moving, or about to.
    pub accent: Rgba,
    /// Ember as a fill.
    pub accent_fill: Rgba,
    /// What sits on an ember fill.
    pub on_accent: Rgba,
    pub selected: Rgba,
    pub selected_idle: Rgba,
    pub danger: Rgba,
    /// What sits on a danger fill.
    pub on_danger: Rgba,
    /// What is behind the folders: the rail and the shelf.
    pub back: Rgba,
    /// Local folder mark and its glyph.
    pub here: Rgba,
    pub on_here: Rgba,
    /// Remote folder mark and its glyph.
    pub there: Rgba,
    pub on_there: Rgba,
    /// Window button hover.
    pub behind: Rgba,
}

impl Palette {
    pub fn of(dark: bool) -> Self {
        if dark {
            Self {
                dark,
                surface: rgb(0x181617),
                raised: rgb(0x272425),
                line: rgb(0x242122),
                well: rgb(0x2b2728),
                field: rgb(0x181617),
                focus: rgb(0xb5afad),
                raised_hover: rgb(0x343031),
                hover: rgb(0x1f1c1d),
                hover_side: rgb(0x1a1819),
                pill: rgb(0x2b2728),
                ink: rgb(0xe9e5e3),
                ink_2: rgb(0xb5afad),
                ink_3: rgb(0x8f8987),
                ink_4: rgb(0x5d5857),
                accent: rgb(0xff8f80),
                accent_fill: rgb(0xeb5560),
                on_accent: rgb(0x1a0c0d),
                selected: rgb(0x352527),
                selected_idle: rgb(0x272324),
                danger: rgb(0xff7168),
                on_danger: rgb(0x181617),
                back: rgb(0x0b0a0b),
                here: rgb(0xefede8),
                on_here: rgb(0x161314),
                there: rgb(0xf0364a),
                on_there: rgb(0x16090b),
                behind: rgb(0x272425),
            }
        } else {
            Self {
                dark,
                surface: rgb(0xffffff),
                raised: rgb(0xffffff),
                line: rgb(0xece8e6),
                well: rgb(0xf1eeec),
                field: rgb(0xf1eeec),
                focus: rgb(0x716865),
                raised_hover: rgb(0xf4f1f0),
                hover: rgb(0xf4f1f0),
                hover_side: rgb(0xdad5d1),
                pill: rgb(0xebe6e4),
                ink: rgb(0x1f1b1a),
                ink_2: rgb(0x5a5452),
                ink_3: rgb(0x756e6c),
                ink_4: rgb(0xada6a4),
                accent: rgb(0xcf3b47),
                accent_fill: rgb(0xdc4450),
                on_accent: rgb(0xffffff),
                selected: rgb(0xfbe8e5),
                selected_idle: rgb(0xf1edeb),
                danger: rgb(0xc62a36),
                on_danger: rgb(0xffffff),
                back: rgb(0xe5e1de),
                here: rgb(0x1d1a1b),
                on_here: rgb(0xefede8),
                there: rgb(0xec3b4c),
                on_there: rgb(0x16090b),
                behind: rgb(0xd5d0cc),
            }
        }
    }
}

/// A colour part of the way from `a` to `b`.
pub fn mix(a: Rgba, b: Rgba, amount: f32) -> Rgba {
    let blend = |x: f32, y: f32| x + (y - x) * amount;
    Rgba {
        r: blend(a.r, b.r),
        g: blend(a.g, b.g),
        b: blend(a.b, b.b),
        a: 1.,
    }
}

/// Corner radii in logical pixels. A menu's 6px inset follows the curve of its rows.
pub mod radius {
    pub const MARK: f32 = 5.;
    pub const INLINE: f32 = 6.;
    pub const KEY: f32 = 7.;
    pub const CONTROL: f32 = 8.;
    pub const HINT: f32 = 9.;
    pub const FIELD: f32 = 11.;
    pub const POPOVER: f32 = CONTROL + super::metric::INSET;
    pub const SHEET: f32 = 18.;
}

/// Sizes shared by more than one view, in points.
pub mod metric {
    /// One list row, everywhere: files, hosts, queue, menus.
    pub const ROW: f32 = 28.;
    /// The rail: toolbar and title bar in one, and the shelf's heading beside it.
    pub const TOOLBAR: f32 = 36.;
    /// The column captions under a toolbar.
    pub const CAPTIONS: f32 = 26.;
    /// A caption above a group in the sidebar.
    pub const SECTION: f32 = 28.;
    pub const SIDEBAR: f32 = 208.;
    /// A square control holding one glyph.
    pub const CONTROL: f32 = 28.;
    pub const FIELD: f32 = 34.;
    pub const ADDRESS: f32 = 40.;
    /// Rows stop this far from the edge of their region.
    pub const INSET: f32 = 6.;
    /// Below this width the sidebar steps aside.
    pub const SIDEBAR_FROM: f32 = 960.;
    /// Below this width the window shows one pane.
    pub const COMPACT_BELOW: f32 = 640.;
    /// Neither pane may be dragged narrower than this.
    pub const PANE_MIN: f32 = 300.;
}
