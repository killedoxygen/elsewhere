//! One line of a list. Everything that is listed is drawn through this: files, the two
//! sides of a comparison, transfers, places, hosts, commands. A line is a fixed run of
//! slots, so the same thing sits at the same place in every list and nothing can drift:
//!
//! ```text
//! | check | indent | lead | icon | name  note ......... | cells | trail |
//! ```
//!
//! The check slot holds a tick box and the lead slot a chevron. A list that uses either
//! for some lines keeps it, empty, for the others. Cells have fixed widths, so headings
//! can sit over them; what trails is set against the line's end.
use crate::{
    icons::{Icon, glyph, object},
    layout::row,
    progress::progress_fill,
    text::{STRONG, caption, detail, label},
    theme::{Palette, metric, radius},
};
use gpui::{prelude::*, *};

/// The tick box or chevron before the icon is this wide.
pub const LEAD: f32 = 16.;
/// One level of nesting is this far in from the one above.
pub const INDENT: f32 = 18.;
/// The space between two slots.
pub const GAP: f32 = 8.;
/// A line starts this far inside its fill.
pub const EDGE: f32 = 4.;
/// Buttons on a line are this tall.
pub const ANSWER: f32 = 22.;

/// Which way the text of a cell is set.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Start,
    End,
}

/// What a line is drawn on.
#[derive(Clone, Copy, PartialEq)]
enum Ground {
    /// Nothing, until the pointer is over it.
    Plain,
    /// Nothing at all: the line cannot be pressed.
    Still,
    /// Chosen, in a list that is in use or one that is not.
    Selected { active: bool },
    /// Holding something that needs attention: answers, or a fill on its way.
    Held,
    /// Lit for a moment, by this much.
    Lit(f32),
    /// The row the keyboard or a path points at.
    Marked,
    /// The place you are in, among places.
    Current,
}

pub struct Line {
    p: Palette,
    check: Option<AnyElement>,
    lead: Option<AnyElement>,
    depth: usize,
    icon: Option<AnyElement>,
    name: SharedString,
    field: Option<AnyView>,
    note: Option<SharedString>,
    ink: Option<Rgba>,
    hover: Rgba,
    alarm: bool,
    strong: bool,
    keep_suffix: bool,
    quiet: bool,
    faint: bool,
    cells: Vec<AnyElement>,
    trail: Vec<AnyElement>,
    ground: Ground,
    above: bool,
    below: bool,
    fill: Option<(u64, f32, bool)>,
}

pub fn line(p: Palette) -> Line {
    Line {
        p,
        check: None,
        lead: None,
        depth: 0,
        icon: None,
        name: SharedString::default(),
        field: None,
        note: None,
        ink: None,
        hover: p.hover,
        alarm: false,
        strong: false,
        keep_suffix: false,
        quiet: false,
        faint: false,
        cells: Vec::new(),
        trail: Vec::new(),
        ground: Ground::Plain,
        above: false,
        below: false,
        fill: None,
    }
}

impl Line {
    pub fn title(&self) -> &SharedString {
        &self.name
    }

    /// A tick box at the start of the line, before any nesting.
    pub fn check(mut self, element: impl IntoElement) -> Self {
        self.check = Some(narrow(Some(element)));
        self
    }

    /// Keep the tick box's slot, empty, in a list where other lines have one.
    pub fn check_kept(mut self) -> Self {
        self.check = Some(narrow(None::<Div>));
        self
    }

    /// Something in the slot before the icon: the chevron that opens a folder in place.
    pub fn lead(mut self, element: impl IntoElement) -> Self {
        self.lead = Some(narrow(Some(element)));
        self
    }

    /// Keep the slot before the icon, empty, so this line's icon sits under the others'.
    pub fn lead_kept(mut self) -> Self {
        self.lead = Some(narrow(None::<Div>));
        self
    }

    pub fn indent(mut self, levels: usize) -> Self {
        self.depth = levels;
        self
    }

    /// A drawn object in its own colours: a file, a folder.
    pub fn object(mut self, icon: Icon) -> Self {
        self.icon = Some(object(icon).into_any_element());
        self
    }

    /// A line glyph in the given ink.
    pub fn glyph(mut self, icon: Icon, ink: Rgba) -> Self {
        self.icon = Some(glyph(icon, ink).into_any_element());
        self
    }

    /// Something else where the icon would be, in the icon's room: a tick box.
    pub fn icon(mut self, element: impl IntoElement) -> Self {
        self.icon = Some(
            row()
                .size(px(ICON))
                .justify_center()
                .child(element)
                .into_any_element(),
        );
        self
    }

    /// Keep the icon's room, empty, so words on this line sit under the names above.
    pub fn icon_kept(mut self) -> Self {
        self.icon = Some(div().size(px(ICON)).into_any_element());
        self
    }

    /// Shorten long filenames in the middle to keep their extension visible.
    pub fn filename(mut self, name: impl Into<SharedString>) -> Self {
        self.keep_suffix = true;
        self.name(name)
    }

    pub fn name(mut self, name: impl Into<SharedString>) -> Self {
        self.name = name.into();
        self
    }

    /// The name is being typed: this field is drawn in its place.
    pub fn field(mut self, field: Option<AnyView>) -> Self {
        self.field = field;
        self
    }

    /// Words after the name, in the quieter tone. They are shown whole when there is
    /// room after the name, and not at all when there is not.
    pub fn note(mut self, note: Option<SharedString>) -> Self {
        self.note = note.filter(|note| !note.is_empty());
        self
    }

    /// The note is about something wrong, and is drawn in the accent.
    pub fn alarm(mut self, alarm: bool) -> Self {
        self.alarm = alarm;
        self
    }

    /// The name in an ink of its own: something that cannot be taken back.
    pub fn ink(mut self, ink: Rgba) -> Self {
        self.ink = Some(ink);
        self
    }

    pub fn strong(mut self, strong: bool) -> Self {
        self.strong = strong;
        self
    }

    /// The name and icon a tone quieter: hidden, or not the point of the line.
    pub fn quiet(mut self, quiet: bool) -> Self {
        self.quiet = quiet;
        self
    }

    /// The whole line fainter: it cannot be acted on as it stands.
    pub fn faint(mut self, faint: bool) -> Self {
        self.faint = faint;
        self
    }

    /// A column after the name, in its fixed width.
    pub fn cell(self, text: impl Into<SharedString>, width: f32, align: Align) -> Self {
        let ink = self.p.ink_3;
        self.cell_in(text, width, align, ink)
    }

    pub fn cell_in(
        mut self,
        text: impl Into<SharedString>,
        width: f32,
        align: Align,
        ink: Rgba,
    ) -> Self {
        self.cells.push(
            detail(text, ink)
                .w(px(width))
                .flex_none()
                .when(align == Align::End, |cell| cell.text_right())
                .into_any_element(),
        );
        self
    }

    /// Something at the end of the line, after the cells: a button, a count, a chevron.
    pub fn trail(mut self, element: impl IntoElement) -> Self {
        self.trail.push(element.into_any_element());
        self
    }

    /// Chosen. `active` is whether the list it is in is the one in use.
    pub fn selected(mut self, selected: bool, active: bool) -> Self {
        if selected {
            self.ground = Ground::Selected { active };
        }
        self
    }

    /// The lines above and below are chosen too, so the fills run together.
    pub fn joined(mut self, above: bool, below: bool) -> Self {
        self.above = above;
        self.below = below;
        self
    }

    /// Holding something that needs attention.
    pub fn held(mut self, held: bool) -> Self {
        if held && self.ground == Ground::Plain {
            self.ground = Ground::Held;
        }
        self
    }

    /// Lit by this much, from 0 to 1, for having just changed.
    pub fn lit(mut self, amount: f32) -> Self {
        if amount > 0. && self.ground == Ground::Plain {
            self.ground = Ground::Lit(amount.clamp(0., 1.));
        }
        self
    }

    /// The line the keyboard or a path points at, in a list with nothing chosen.
    pub fn marked(mut self, marked: bool) -> Self {
        if marked && self.ground == Ground::Plain {
            self.ground = Ground::Marked;
        }
        self
    }

    /// The place you are in, among places: filled, and its name stronger.
    pub fn current(mut self, current: bool) -> Self {
        if current {
            self.ground = Ground::Current;
            self.strong = true;
        }
        self
    }

    /// On a raised surface the normal pane hover would darken the row.
    pub fn raised(mut self) -> Self {
        self.hover = self.p.raised_hover;
        self
    }

    /// The line is on the shelf, whose ground is darker: the pointer shows in its tone.
    pub fn aside(mut self) -> Self {
        self.hover = self.p.hover_side;
        self
    }

    /// Never changes under the pointer: there is nothing to press.
    pub fn still(mut self) -> Self {
        if self.ground == Ground::Plain {
            self.ground = Ground::Still;
        }
        self
    }

    /// The line fills in to this share. The number tells one filling from another.
    pub fn fill(mut self, fill: Option<(u64, f32)>, reduce_motion: bool) -> Self {
        self.fill = fill.map(|(id, share)| (id, share, reduce_motion));
        self
    }

    /// The line itself, as wide and as tall as what it is put in.
    pub fn into_div(self) -> Div {
        let p = self.p;
        // Words with nothing before them keep a little more air from the fill's edge.
        let bare =
            self.check.is_none() && self.lead.is_none() && self.icon.is_none() && self.depth == 0;
        let mut line = row()
            .relative()
            .w_full()
            .h_full()
            .pl(px(if bare { GAP } else { EDGE }))
            .pr(px(GAP))
            .gap(px(GAP))
            .rounded(px(radius::CONTROL));
        let hover = self.hover;
        line = match self.ground {
            Ground::Plain => line.hover(move |style| style.bg(hover)),
            Ground::Still => line,
            Ground::Selected { active } => line
                .bg(if active { p.selected } else { p.selected_idle })
                .when(self.above, |r| r.rounded_t_none())
                .when(self.below, |r| r.rounded_b_none()),
            Ground::Held => line.bg(p.selected_idle),
            Ground::Lit(amount) => line.bg(p.surface.blend(Rgba {
                a: amount,
                ..p.selected
            })),
            Ground::Marked => line.bg(p.hover),
            Ground::Current => line.bg(p.raised_hover),
        };
        if let Some((id, share, reduce_motion)) = self.fill {
            line = line.child(progress_fill(id, share, p.selected, reduce_motion));
        }
        line = line.children(self.check);
        if self.depth > 0 {
            line = line.child(div().w(px(self.depth as f32 * INDENT)).flex_none());
        }
        line = line.children(self.lead);
        if let Some(icon) = self.icon {
            line = line.child(
                div()
                    .flex_none()
                    .when(self.quiet, |icon| icon.opacity(0.5))
                    .child(icon),
            );
        }
        // One line of words. A note that does not fit whole wraps below it, out of
        // sight: it is shown whole or not at all, never cut short.
        let mut name = row().flex_1().min_w_0().gap(px(6.)).overflow_hidden();
        if self.field.is_none() {
            name = name
                .flex_wrap()
                .content_start()
                .h(px(WORDS))
                .line_height(px(WORDS));
        }
        name = match self.field {
            Some(field) => name.child(name_field(row().flex_1(), field, p)),
            // A line can be words alone, under the names of the lines above it.
            None if self.name.is_empty() => name,
            // The name gives way last: a note is shortened before it is.
            None => name.child(
                label(self.name)
                    .flex_shrink_0()
                    .max_w_full()
                    .when(self.keep_suffix, |name| name.text_ellipsis_middle())
                    .when(self.strong, |name| name.font_weight(STRONG))
                    .when(self.quiet, |name| name.text_color(p.ink_3))
                    .when_some(self.ink, |name, ink| name.text_color(ink)),
            ),
        };
        if let Some(note) = self.note {
            name = name.child(
                div()
                    .flex_none()
                    .whitespace_nowrap()
                    .text_color(if self.alarm { p.accent } else { p.ink_3 })
                    .child(note),
            );
        }
        line.child(name)
            .children(self.cells)
            .children(self.trail)
            .when(self.faint, |line| line.opacity(0.5))
    }

    /// The line at one row's height, as wide as what holds it: for a list inside
    /// something that already keeps its own margin, such as a menu or the shelf.
    pub fn into_row(self) -> Div {
        self.into_div().h(px(metric::ROW)).flex_none()
    }
}

/// The height of the words on a line.
const WORDS: f32 = 20.;

/// An icon's room on a line.
const ICON: f32 = 24.;

/// A slot before the icon, with something in the middle of it or nothing.
fn narrow(element: Option<impl IntoElement>) -> AnyElement {
    row()
        .w(px(LEAD))
        .h_full()
        .flex_none()
        .justify_center()
        .children(element)
        .into_any_element()
}

/// A field being typed in has its full size and focus from the first frame.
/// Put the emphasis on the border, leaving the selection and caret stationary.
pub fn name_field(frame: Div, field: AnyView, p: Palette) -> impl IntoElement {
    frame
        .h(px(ANSWER))
        .px(px(7.))
        .rounded(px(radius::INLINE))
        .bg(p.field)
        .child(field)
        .with_animation(
            "name-field",
            crate::motion::entrance(120),
            move |frame, t| crate::ring(frame, crate::mix(p.ink_4, p.focus, t)),
        )
}

/// Turn the disclosure in its own slot. At rest use the same cached glyphs
/// as the rest of the window. Only a moving chevron needs a path.
pub fn opener(open: bool, ink: Rgba) -> impl IntoElement {
    div().size(px(22.)).flex_none().with_spring(
        "disclosure",
        crate::motion::switch(open),
        move |slot, t| {
            if t == 0. || t == 1. {
                let icon = if t == 1. {
                    Icon::SortDown
                } else {
                    Icon::ChevronRight
                };
                return slot.child(glyph(icon, ink).size(px(22.)));
            }
            slot.child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, w, _| {
                        let (s, c) = (t * std::f32::consts::FRAC_PI_2).sin_cos();
                        let rotate =
                            |x, y| bounds.center() + point(px(x * c - y * s), px(x * s + y * c));
                        let mut path = PathBuilder::stroke(px(1.4));
                        path.move_to(rotate(-1.45, -3.));
                        path.line_to(rotate(1.5, 0.));
                        path.line_to(rotate(-1.45, 3.));
                        if let Ok(path) = path.build() {
                            w.paint_path(path, ink);
                        }
                    },
                )
                .size_full(),
            )
        },
    )
}

/// A button at the end of a line. The line under the pointer is already filled, so only
/// the glyph answers. The whole end of the line can be pressed, with the glyph as far in
/// as the icon at its start.
pub fn end_button(face: impl IntoElement) -> Div {
    row()
        .group("line-end")
        .w(px(EDGE * 2. + ICON))
        .h_full()
        .mr(px(-GAP))
        .flex_none()
        .justify_center()
        .child(
            row()
                .opacity(0.6)
                .group_hover("line-end", |face| face.opacity(1.))
                .child(face),
        )
}

/// What a group of lines is, said above it in the quietest tone. More can be put at
/// its end.
pub fn heading(title: impl Into<SharedString>, p: Palette) -> Div {
    row()
        .h(px(metric::SECTION))
        .w_full()
        .flex_none()
        .px(px(GAP))
        .gap(px(GAP))
        .child(caption(title, p).flex_1())
}

/// One row's height, inset from the edges of its list, around a line that answers to
/// the pointer.
pub fn slot(line: impl IntoElement) -> Div {
    div()
        .w_full()
        .h(px(metric::ROW))
        .flex_none()
        .px(px(metric::INSET))
        .child(line)
}

/// A button small enough to sit on a line. `lead` is the one to press.
pub fn answer(text: impl Into<SharedString>, lead: bool, quiet: bool, p: Palette) -> Div {
    use crate::controls::{button, primary};
    let face = if lead {
        primary(text, p)
    } else if quiet {
        button(text, p).text_color(p.ink_2)
    } else {
        button(text, p).font_weight(STRONG)
    };
    face.h(px(ANSWER)).px(px(8.))
}
