//! A single-line editor shared by address, filter, dialog and askpass fields.
//! Offsets inside the buffer are byte positions. GPUI exchanges UTF-16 ranges
//! with native text services, including during composition.
use crate::theme::Palette;
use gpui::{prelude::*, *};
use std::{ops::Range, time::Duration};
use unicode_segmentation::UnicodeSegmentation;
use zeroize::Zeroize;

pub struct Changed;
impl EventEmitter<Changed> for Input {}

pub struct Input {
    pub focus: FocusHandle,
    pub value: String,
    pub hint: &'static str,
    pub palette: Palette,
    secret: bool,
    anchor: usize,
    cursor: usize,
    marked: Option<Range<usize>>,
    layout: Option<(ShapedLine, Point<Pixels>)>,
    selecting: bool,
    offset: Pixels,
    caret_on: bool,
    blink: Option<Task<()>>,
}

impl Drop for Input {
    fn drop(&mut self) {
        if self.secret {
            self.value.zeroize();
        }
    }
}

fn byte_at(text: &str, units: usize) -> usize {
    let mut counted = 0;
    for (i, c) in text.char_indices() {
        if counted >= units {
            return i;
        }
        counted += c.len_utf16();
    }
    text.len()
}
fn bytes(text: &str, range: Range<usize>) -> Range<usize> {
    byte_at(text, range.start)..byte_at(text, range.end)
}

impl Input {
    /// Leave room for the caret even when another field has focus.
    pub const HINT_INSET: f32 = 6.;

    pub fn new(secret: bool, palette: Palette, cx: &mut Context<Self>) -> Self {
        Self {
            focus: cx.focus_handle(),
            value: String::new(),
            hint: "",
            palette,
            secret,
            anchor: 0,
            cursor: 0,
            marked: None,
            layout: None,
            selecting: false,
            offset: px(0.),
            caret_on: true,
            blink: None,
        }
    }
    fn restart_caret(&mut self) {
        self.blink = None;
        self.caret_on = true;
    }

    /// The next render arms one timer. Removing the field stops the loop.
    fn show_caret(&mut self, window: &Window, cx: &mut Context<Self>) -> bool {
        if !self.focus.is_focused(window)
            || !window.is_window_active()
            || !self.selection().is_empty()
            || self.marked.is_some()
            || cx.reduce_motion()
        {
            self.restart_caret();
        } else if self.blink.is_none() {
            self.blink = Some(cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(530))
                    .await;
                let _ = this.update(cx, |field, cx| {
                    field.blink = None;
                    field.caret_on = !field.caret_on;
                    cx.notify();
                });
            }));
        }
        self.caret_on
    }

    pub fn reset(
        &mut self,
        value: &str,
        select: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.value = value.to_owned();
        self.cursor = value.len();
        self.anchor = if select { 0 } else { self.cursor };
        self.marked = None;
        self.layout = None;
        self.offset = px(0.);
        self.focus.focus(window, cx);
        self.restart_caret();
        window.notify_text_input_changed(&self.focus);
        cx.notify();
    }
    /// Select part of the text, by byte positions.
    pub fn select(&mut self, range: Range<usize>, cx: &mut Context<Self>) {
        self.cursor = self.value.floor_char_boundary(range.end);
        self.anchor = self.value.floor_char_boundary(range.start.min(self.cursor));
        cx.notify();
    }
    fn selection(&self) -> Range<usize> {
        self.cursor.min(self.anchor)..self.cursor.max(self.anchor)
    }
    pub fn composing(&self) -> bool {
        self.marked.is_some()
    }
    pub fn take_secret(&mut self) -> zeroize::Zeroizing<String> {
        debug_assert!(self.secret);
        self.anchor = 0;
        self.cursor = 0;
        self.marked = None;
        self.layout = None;
        std::mem::take(&mut self.value).into()
    }
    fn utf16(&self, range: Range<usize>) -> Range<usize> {
        let start = self.value[..range.start].encode_utf16().count();
        start..start + self.value[range].encode_utf16().count()
    }
    fn x(&self, line: &ShapedLine, i: usize) -> Pixels {
        line.x_for_index(if self.secret {
            self.value[..i].chars().count() * '•'.len_utf8()
        } else {
            i
        })
    }
    fn hit(&self, pos: Point<Pixels>) -> usize {
        let Some((line, origin)) = &self.layout else {
            return self.cursor;
        };
        if self.value.is_empty() {
            return 0;
        }
        let at = line.closest_index_for_x(pos.x - origin.x);
        if self.secret {
            self.value
                .char_indices()
                .nth(at / '•'.len_utf8())
                .map_or(self.value.len(), |(i, _)| i)
        } else {
            self.value.floor_char_boundary(at)
        }
    }
    fn move_to(&mut self, i: usize, extend: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.cursor = i;
        if !extend {
            self.anchor = i;
        }
        self.restart_caret();
        window.notify_text_selection_changed(&self.focus);
        cx.notify();
    }
    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.prefer_character_input || self.marked.is_some() {
            return;
        }
        let m = event.keystroke.modifiers;
        let command = m.secondary(cx);
        let key = event.keystroke.key.as_str();
        let range = self.selection();
        let left = || {
            self.value[..self.cursor]
                .grapheme_indices(true)
                .next_back()
                .map_or(0, |(i, _)| i)
        };
        let right = || {
            self.cursor
                + self.value[self.cursor..]
                    .graphemes(true)
                    .next()
                    .map_or(0, str::len)
        };
        match key {
            "a" if command => {
                self.anchor = 0;
                self.move_to(self.value.len(), true, window, cx);
            }
            "v" if command => {
                if let Some(item) = cx.read_from_clipboard() {
                    self.paste(item, window, cx)
                }
            }
            "c" | "x" if command => {
                if !self.secret && !range.is_empty() {
                    cx.write_to_clipboard(ClipboardItem::new_string(self.value[range].into()));
                    if key == "x" {
                        self.replace_text_in_range(None, "", window, cx)
                    }
                }
            }
            "left" | "right" | "end" | "home" => {
                let to = match key {
                    "home" => 0,
                    "end" => self.value.len(),
                    "left" if command => 0,
                    "right" if command => self.value.len(),
                    "left" if !range.is_empty() && !m.shift => range.start,
                    "right" if !range.is_empty() && !m.shift => range.end,
                    "left" => left(),
                    _ => right(),
                };
                self.move_to(to, m.shift, window, cx)
            }
            "backspace" | "delete" => {
                if range.is_empty() {
                    self.anchor = if key == "backspace" { left() } else { right() };
                }
                self.replace_text_in_range(None, "", window, cx)
            }
            _ => return,
        }
        window.prevent_default();
        cx.stop_propagation();
    }
    fn replace(&mut self, range: Option<Range<usize>>, text: &str) -> Range<usize> {
        let dest = range
            .map(|r| bytes(&self.value, r))
            .or(self.marked.take())
            .unwrap_or_else(|| self.selection());
        let value = text.replace(['\n', '\r', '\0'], "");
        let inserted = dest.start..dest.start + value.len();
        self.value.replace_range(dest, &value);
        self.anchor = inserted.end;
        self.cursor = inserted.end;
        self.layout = None;
        inserted
    }
    fn changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.restart_caret();
        window.notify_text_input_changed(&self.focus);
        if !self.secret {
            cx.emit(Changed)
        }
        cx.notify()
    }
}
impl EntityInputHandler for Input {
    fn set_selected_text_range(
        &mut self,
        range: Range<usize>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let selection = bytes(&self.value, range);
        self.anchor = selection.start;
        self.cursor = selection.end;
        cx.notify();
    }
    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.value.encode_utf16().count())
    }
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        if self.secret {
            return None;
        }
        let r = bytes(&self.value, range);
        *actual = Some(self.utf16(r.clone()));
        Some(self.value[r].to_owned())
    }
    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.utf16(self.selection()),
            reversed: self.cursor < self.anchor,
        })
    }
    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked.clone().map(|r| self.utf16(r))
    }
    fn unmark_text(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.marked = None;
        self.changed(w, cx)
    }
    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.replace(range, text);
        self.changed(w, cx)
    }
    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selection: Option<Range<usize>>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let inserted = self.replace(range, text);
        if let Some(r) = selection {
            let sel = bytes(&self.value[inserted.clone()], r);
            self.anchor = inserted.start + sel.start;
            self.cursor = inserted.start + sel.end;
        }
        self.marked = (!inserted.is_empty()).then_some(inserted);
        self.changed(w, cx)
    }
    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        b: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let (line, origin) = self.layout.as_ref()?;
        let r = bytes(&self.value, range);
        Some(Bounds::from_corners(
            point(origin.x + self.x(line, r.start), b.top()),
            point(origin.x + self.x(line, r.end), b.bottom()),
        ))
    }
    fn character_index_for_point(
        &mut self,
        pos: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        Some(self.value[..self.hit(pos)].encode_utf16().count())
    }
}
impl Render for Input {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let entity = cx.entity();
        let p = self.palette;
        let placeholder = self.value.is_empty();
        let display = if placeholder {
            self.hint.into()
        } else if self.secret {
            "•".repeat(self.value.chars().count()).into()
        } else {
            SharedString::from(self.value.clone())
        };
        let focused = self.focus.is_focused(window);
        let caret_visible = self.show_caret(window, cx);
        div()
            .id("text-input")
            .role(if self.secret {
                Role::PasswordInput
            } else {
                Role::TextInput
            })
            .aria_label(if !self.hint.is_empty() {
                self.hint
            } else if self.secret {
                "Password"
            } else {
                "Text"
            })
            .when(!self.secret, |field| field.aria_value(self.value.clone()))
            .track_focus(&self.focus)
            .size_full()
            .cursor_text()
            .overflow_hidden()
            .on_key_down(cx.listener(Self::key))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, e: &MouseDownEvent, w, cx| {
                    this.focus.focus(w, cx);
                    this.selecting = true;
                    if e.click_count > 1 {
                        this.anchor = 0;
                        this.move_to(this.value.len(), true, w, cx)
                    } else {
                        this.move_to(this.hit(e.position), e.modifiers.shift, w, cx)
                    }
                }),
            )
            .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, w, cx| {
                if this.selecting && e.dragging() {
                    this.move_to(this.hit(e.position), true, w, cx)
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.selecting = false),
            )
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, w, cx| {
                        let style = w.text_style();
                        // A field is written in the ink of whatever it sits on. Where that
                        // is not the window's own ink, the caret and the selection follow it.
                        let ink = style.color;
                        let own = Rgba::from(ink) == p.ink;
                        let faint = |alpha: f32| Hsla { a: alpha, ..ink };
                        let run = TextRun {
                            len: display.len(),
                            font: style.font(),
                            color: match (placeholder, own) {
                                (true, true) => p.ink_2.into(),
                                (true, false) => faint(0.55),
                                (false, _) => ink,
                            },
                            background_color: None,
                            underline: None,
                            strikethrough: None,
                        };
                        let line = w.text_system().shape_line(
                            display,
                            style.font_size.to_pixels(w.rem_size()),
                            &[run],
                            None,
                        );
                        let input = entity.read(cx);
                        w.handle_input(
                            &input.focus,
                            ElementInputHandler::new(bounds, entity.clone()),
                            cx,
                        );
                        let caret = input.x(&line, input.cursor);
                        let offset = input
                            .offset
                            .min(caret)
                            .max(caret - bounds.size.width + px(3.))
                            .max(px(0.));
                        let origin = point(bounds.left() - offset, bounds.top());
                        let x = |i| origin.x + input.x(&line, i);
                        let top = bounds.center().y - px(9.);
                        if focused {
                            let r = input.selection();
                            if !r.is_empty() {
                                w.paint_quad(fill(
                                    Bounds::new(
                                        point(x(r.start), top),
                                        size(x(r.end) - x(r.start), px(18.)),
                                    ),
                                    faint(0.18),
                                ));
                            } else if caret_visible {
                                w.paint_quad(fill(
                                    Bounds::new(
                                        point(origin.x + caret, top),
                                        size(px(2.), px(18.)),
                                    ),
                                    ink,
                                ));
                            }
                            if let Some(r) = &input.marked {
                                w.paint_quad(fill(
                                    Bounds::new(
                                        point(x(r.start), top + px(18.)),
                                        size(x(r.end) - x(r.start), px(1.)),
                                    ),
                                    p.ink_2,
                                ));
                            }
                        }
                        let pos = if placeholder {
                            origin + point(px(Self::HINT_INSET), px(0.))
                        } else {
                            origin
                        };
                        let _ = line.paint(pos, bounds.size.height, TextAlign::Left, None, w, cx);
                        entity.update(cx, |field, _| {
                            field.layout = Some((line, origin));
                            field.offset = offset;
                        });
                    },
                )
                .size_full(),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::bytes;

    #[test]
    fn native_offsets_respect_surrogate_pairs() {
        let text = "a🚀文b";
        assert_eq!(&text[bytes(text, 1..3)], "🚀");
        assert_eq!(&text[bytes(text, 3..40)], "文b");
    }
}
