//! Open a window, and stand in for the title bar the system no longer draws.
use crate::{
    icons::{Icon, glyph},
    layout::row,
    theme::{Palette, metric},
    tooltip::hint,
};
use gpui::{prelude::*, *};
use std::borrow::Cow;

/// Who draws the title bar. A main window keeps its own, on its top strip; a small window
/// such as a password prompt leaves it to the system.
#[derive(Clone, Copy, PartialEq)]
pub enum Frame {
    System,
    Own,
}

/// Start the application with one window and the bundled type.
pub fn launch<T: Render + 'static>(
    title: &'static str,
    app_id: &'static str,
    frame: Frame,
    initial: [f32; 2],
    minimum: [f32; 2],
    make: impl FnOnce(&mut Window, &mut Context<T>) -> T + 'static,
) {
    gpui_platform::application().run(move |cx| {
        cx.set_text_rendering_mode(TextRenderingMode::Grayscale);
        let fonts = [
            include_bytes!("../assets/Inter-420.ttf").as_slice(),
            include_bytes!("../assets/Inter-590.ttf").as_slice(),
        ]
        .map(Cow::Borrowed);
        cx.text_system()
            .add_fonts(fonts.into())
            .expect("bundled Inter fonts");
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit()
            }
        })
        .detach();
        let own = frame == Frame::Own;
        let bounds = Bounds::centered(None, size(px(initial[0]), px(initial[1])), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(minimum[0]), px(minimum[1]))),
            titlebar: Some(TitlebarOptions {
                title: Some(title.into()),
                appears_transparent: own,
                traffic_light_position: own.then(|| point(px(14.), px(LIGHTS_INSET))),
            }),
            window_decorations: own.then_some(WindowDecorations::Client),
            app_id: Some(app_id.to_owned()),
            ..Default::default()
        };
        let open = cx.open_window(options, move |w, cx| {
            w.set_window_title(title);
            cx.new(|cx| make(w, cx))
        });
        cx.spawn(async move |cx| {
            if let Err(e) = open.await {
                eprintln!("Could not open {title}. {e:#}");
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
        cx.activate(true);
    })
}

pub fn system_dark(window: &Window) -> bool {
    matches!(
        window.appearance(),
        WindowAppearance::Dark | WindowAppearance::VibrantDark
    )
}

// GPUI applies this inset above and below AppKit's 16 pt button frame.
// The visible disc is smaller than the frame.
const LIGHTS_INSET: f32 = (metric::TOOLBAR - 16.) / 2.;
/// Room for the three lights macOS draws at the start of the strip.
pub const LIGHTS: f32 = 76.;
/// The three window buttons and the air before them.
pub const BUTTONS: f32 = 14. + 3. * metric::CONTROL + 4.;

/// What a view remembers about a frame it draws itself.
#[derive(Default)]
pub struct Chrome {
    /// The system draws no buttons, so the view must.
    pub buttons: bool,
    pub maximized: bool,
    /// The pointer went down on an empty part of the strip and has not moved yet.
    grabbed: bool,
}

impl Chrome {
    /// Read the window's state. Call once a frame, before drawing.
    pub fn read(&mut self, w: &Window) {
        self.maximized = w.is_maximized();
        // macOS draws its own lights. Windows always leaves the buttons to the view; Linux
        // does when the compositor agreed to client decorations.
        self.buttons = cfg!(target_os = "windows")
            || cfg!(not(target_os = "macos"))
                && matches!(w.window_decorations(), Decorations::Client { .. });
    }

    /// Whether the edges of the window have to resize it.
    pub fn resizable_edges(&self) -> bool {
        self.buttons && !self.maximized && cfg!(not(target_os = "windows"))
    }

    /// Hand the window to the system once the pointer really drags it. A plain click on the
    /// strip must not leave the window following the pointer. True when a move began.
    pub fn moved(&mut self, e: &MouseMoveEvent, w: &mut Window) -> bool {
        if std::mem::take(&mut self.grabbed) && e.dragging() {
            w.start_window_move();
            return true;
        }
        false
    }

    pub fn released(&mut self) {
        self.grabbed = false
    }
}

/// A view whose top strip is also its title bar.
pub trait Framed: Sized + 'static {
    fn chrome(&mut self) -> &mut Chrome;
    /// The close button was pressed. Remove the window, or ask first.
    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>);
}

/// An empty part of the strip: it drags the window, and a double click zooms it.
pub fn grip<V: Framed>(id: impl Into<ElementId>, cx: &Context<V>) -> Stateful<Div> {
    let grip = div().flex_1().h_full().id(id);
    #[cfg(target_os = "windows")]
    let grip = grip.window_control_area(WindowControlArea::Drag);
    grip.on_mouse_down(
        MouseButton::Left,
        cx.listener(|view, e: &MouseDownEvent, w, _| {
            if e.click_count < 2 {
                view.chrome().grabbed = true
            } else if cfg!(target_os = "macos") {
                w.titlebar_double_click()
            } else {
                w.zoom_window()
            }
        }),
    )
}

/// Minimise, maximise and close, drawn in the same line as every other glyph.
pub fn buttons<V: Framed>(maximized: bool, p: Palette, cx: &Context<V>) -> Div {
    let face = |id: &'static str, mark: AnyElement| {
        row()
            .justify_center()
            .size(px(metric::CONTROL))
            .flex_none()
            .rounded(px(crate::radius::CONTROL))
            .child(mark)
            .id(id)
    };
    let dash = div()
        .w(px(10.))
        .h(px(1.5))
        .rounded(px(1.))
        .bg(p.ink_2)
        .into_any_element();
    let frame = div()
        .size(px(10.))
        .rounded(px(3.))
        .border(px(1.5))
        .border_color(p.ink_2)
        .into_any_element();
    // On the fill it gains under the pointer, the cross is drawn in that fill's own ink.
    let cross = |ink: Rgba, over: bool| {
        div()
            .absolute()
            .inset_0()
            .opacity(if over { 0. } else { 1. })
            .group_hover("close", move |s| s.opacity(if over { 1. } else { 0. }))
            .child(glyph(Icon::Close, ink))
    };
    let cross = div()
        .relative()
        .size(px(24.))
        .child(cross(p.ink_2, false))
        .child(cross(p.on_there, true))
        .into_any_element();
    let minimise = face("minimise", dash)
        .hover(move |s| s.bg(p.behind))
        .tooltip(hint("Minimise", p));
    let maximise = face("maximise", frame)
        .hover(move |s| s.bg(p.behind))
        .tooltip(hint(if maximized { "Restore" } else { "Maximise" }, p));
    let close = face("close", cross)
        .group("close")
        .hover(move |s| s.bg(p.there))
        .tooltip(hint("Close", p));
    #[cfg(target_os = "windows")]
    let (minimise, maximise, close) = {
        let _ = cx;
        (
            minimise.window_control_area(WindowControlArea::Min),
            maximise.window_control_area(WindowControlArea::Max),
            close.window_control_area(WindowControlArea::Close),
        )
    };
    #[cfg(not(target_os = "windows"))]
    let (minimise, maximise, close) = (
        minimise.on_click(cx.listener(|_, _, w, _| w.minimize_window())),
        maximise.on_click(cx.listener(|_, _, w, _| w.zoom_window())),
        close.on_click(cx.listener(|view, _, w, cx| view.close(w, cx))),
    );
    row()
        .flex_none()
        .gap(px(2.))
        .ml(px(14.))
        .child(minimise)
        .child(maximise)
        .child(close)
}

/// Without the system's frame nothing resizes the window, so its edges do.
pub fn edges<V: 'static>(cx: &Context<V>) -> Vec<Stateful<Div>> {
    use ResizeEdge::*;
    const EDGE: f32 = 5.;
    const CORNER: f32 = 8.;
    let zone = |id: &'static str, edge: ResizeEdge, cursor: CursorStyle| {
        div().absolute().id(id).cursor(cursor).on_mouse_down(
            MouseButton::Left,
            cx.listener(move |_, _, w, cx| {
                cx.stop_propagation();
                w.start_window_resize(edge)
            }),
        )
    };
    let (ns, ew) = (CursorStyle::ResizeUpDown, CursorStyle::ResizeLeftRight);
    let (down, up) = (
        CursorStyle::ResizeUpLeftDownRight,
        CursorStyle::ResizeUpRightDownLeft,
    );
    vec![
        zone("edge-top", Top, ns)
            .top_0()
            .left(px(CORNER))
            .right(px(CORNER))
            .h(px(EDGE)),
        zone("edge-bottom", Bottom, ns)
            .bottom_0()
            .left(px(CORNER))
            .right(px(CORNER))
            .h(px(EDGE)),
        zone("edge-left", Left, ew)
            .left_0()
            .top(px(CORNER))
            .bottom(px(CORNER))
            .w(px(EDGE)),
        zone("edge-right", Right, ew)
            .right_0()
            .top(px(CORNER))
            .bottom(px(CORNER))
            .w(px(EDGE)),
        zone("corner-top-left", TopLeft, down)
            .top_0()
            .left_0()
            .size(px(CORNER)),
        zone("corner-bottom-right", BottomRight, down)
            .bottom_0()
            .right_0()
            .size(px(CORNER)),
        zone("corner-top-right", TopRight, up)
            .top_0()
            .right_0()
            .size(px(CORNER)),
        zone("corner-bottom-left", BottomLeft, up)
            .bottom_0()
            .left_0()
            .size(px(CORNER)),
    ]
}
