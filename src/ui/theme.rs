//! Design tokens: colour, size and type. Nothing here draws.
use gpui::{Rgba, rgb};

/// Every colour the interface uses, for one theme.
#[derive(Clone, Copy)]
pub struct Palette {
    /// The sidebar and anything else that stands beside the content.
    pub side: Rgba,
    /// The content itself: both panes and the welcome page.
    pub surface: Rgba,
    /// Menus, dialogs and toasts.
    pub raised: Rgba,
    /// The rule between two regions.
    pub line: Rgba,
    /// The edge of a field or a quiet button.
    pub line_strong: Rgba,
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
}

impl Palette {
    pub fn of(dark: bool) -> Self {
        if dark {
            Self {
                side: rgb(0x101011),
                surface: rgb(0x202021),
                raised: rgb(0x29292a),
                line: rgb(0x343435),
                line_strong: rgb(0x434345),
                hover: rgb(0x2a2a2b),
                hover_side: rgb(0x202021),
                pill: rgb(0x303031),
                ink: rgb(0xeeedec),
                ink_2: rgb(0xb5b4b2),
                ink_3: rgb(0xa1a0a1),
                ink_4: rgb(0x78737b),
                accent: rgb(0xff8979),
                accent_fill: rgb(0xff6260),
                on_accent: rgb(0x1a0c0d),
                selected: rgb(0x403e3d),
                selected_idle: rgb(0x2b2a2b),
                danger: rgb(0xff7168),
                on_danger: rgb(0x202021),
            }
        } else {
            Self {
                side: rgb(0xebeae7),
                surface: rgb(0xffffff),
                raised: rgb(0xffffff),
                line: rgb(0xe9e9e7),
                line_strong: rgb(0xd6d1cf),
                hover: rgb(0xf4f4f3),
                hover_side: rgb(0xe0ded9),
                pill: rgb(0xeae9e8),
                ink: rgb(0x1f1b1a),
                ink_2: rgb(0x5a5452),
                ink_3: rgb(0x756e6c),
                ink_4: rgb(0xada6a4),
                accent: rgb(0xba2236),
                accent_fill: rgb(0xcc2436),
                on_accent: rgb(0xffffff),
                selected: rgb(0xe6e4df),
                selected_idle: rgb(0xf4f3f2),
                danger: rgb(0xc62a36),
                on_danger: rgb(0xffffff),
            }
        }
    }
}

/// Sizes shared by more than one view, in points.
pub mod metric {
    /// One list row, everywhere: files, hosts, queue, menus.
    pub const ROW: f32 = 28.;
    /// The pane navigation bar and sidebar heading.
    pub const TOOLBAR: f32 = 52.;
    /// The column captions under a toolbar.
    pub const CAPTIONS: f32 = 26.;
    /// A caption above a group in the sidebar.
    pub const SECTION: f32 = 28.;
    pub const SIDEBAR: f32 = 208.;
    /// A square control holding one glyph.
    pub const CONTROL: f32 = 28.;
    /// Rows stop this far from the edge of their region.
    pub const INSET: f32 = 9.;
    /// Below this width the sidebar steps aside.
    pub const SIDEBAR_FROM: f32 = 960.;
    /// Below this width the window shows one pane.
    pub const COMPACT_BELOW: f32 = 640.;
    /// Neither pane may be dragged narrower than this.
    pub const PANE_MIN: f32 = 300.;
    /// The Modified column is dropped from panes narrower than this.
    pub const MODIFIED_FROM: f32 = 440.;
}
