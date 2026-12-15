//! Direction keys move one proposed split. A proposal owns no tabs,
//! sessions or host lookups. Only accepting it changes the workspace.
mod drag;
mod face;
mod handoff;
mod motion;
mod target;
pub(super) use handoff::Handoff;
use target::Target;
#[cfg(test)]
mod tests;
mod view;

use super::*;
use crate::model::{Direction, Folders};
use layout::Rect;
use std::time::Instant;

const QUICK_OPEN_DELAY: Duration = Duration::from_millis(1500);

pub(super) struct Placement {
    source: PaneId,
    /// Only an untouched keyboard shortcut can accept the default split.
    open_at: Option<Instant>,
    pointer: Option<drag::Pointer>,
    panes: Vec<(PaneId, Rect)>,
    target: Target,
    history: Vec<Target>,
    slot: Option<Rect>,
    overview: Vec<(Rect, bool)>,
    slide: motion::Slide,
}

impl Placement {
    fn new(source: PaneId, folders: &Folders, layout: &Layout) -> Self {
        let fits = |edge| {
            let (tree, _) = folders.preview_split(source, edge);
            layout.fits(&tree)
        };
        let initial = if !fits(Direction::Right) && fits(Direction::Down) {
            Direction::Down
        } else {
            Direction::Right
        };
        Self {
            source,
            open_at: None,
            pointer: None,
            panes: layout.panes.clone(),
            target: Target {
                pane: source,
                edge: initial,
            },
            history: vec![],
            slot: None,
            overview: vec![],
            slide: motion::Slide::default(),
        }
    }

    pub(super) fn dragging(&self) -> bool {
        self.pointer.is_some()
    }

    fn steer(&mut self, edge: Direction) {
        self.open_at = None;
        let next = if self.history.is_empty() {
            Target {
                pane: self.source,
                edge,
            }
        } else {
            self.target.turn(edge, &self.panes)
        };
        if self.history.is_empty() || next != self.target {
            self.history.push(self.target);
            self.target = next;
        }
    }

    fn undo(&mut self) {
        if let Some(previous) = self.history.pop() {
            self.target = previous;
        }
    }

    /// No synthetic ID reaches the folder views or accessibility tree.
    fn measure(&mut self, folders: &Folders, width: f32, height: f32, shelf: f32) -> Layout {
        let shown = self.slide.shown.unwrap_or(self.target);
        let (tree, new) = folders.preview_split(shown.pane, shown.edge);
        let mut layout = Layout::new(width, height, shelf, &tree, self.source, false);
        self.overview.clear();
        if layout.compact {
            self.overview = layout.overview(&tree, new);
        } else {
            layout.unfold(shown.pane, new, self.slide.progress);
        }
        self.slot = Some(layout.rect(new));
        layout.panes.retain(|(id, _)| *id != new);
        layout
    }
}

impl Desktop {
    pub(super) fn placement_shortcut(&mut self, source: PaneId) {
        self.start_placement(source);
        if let Some(plan) = &mut self.placement {
            plan.open_at = Some(Instant::now() + QUICK_OPEN_DELAY);
        }
    }

    pub(super) fn start_placement(&mut self, source: PaneId) {
        self.handoff = None;
        self.resizing = None;
        self.column_drag = None;
        if self.app.folders.empty() {
            self.split_pane(source, Axis::Columns);
        } else {
            self.placement = Some(Placement::new(source, &self.app.folders, &self.layout));
        }
    }

    pub(super) fn preview_layout(
        &mut self,
        width: f32,
        height: f32,
        shelf: f32,
        w: &Window,
        cx: &Context<Self>,
    ) -> Option<Layout> {
        let current = self.placement.as_ref()?;
        let panes = self.app.folders.panes();
        if self.settings.is_some()
            || self.view.dialog.is_some()
            || matches!(self.menu, Some((menu, _)) if !matches!(menu, Menu::Placement))
            || self.shown_login().is_some()
            || !panes.contains(&current.source)
            || !panes.contains(&current.target.pane)
            || current
                .slide
                .shown
                .is_some_and(|s| !panes.contains(&s.pane))
        {
            self.placement = None;
            if matches!(self.menu, Some((Menu::Placement, _))) {
                self.menu = None;
            }
            return None;
        }
        let plan = self.placement.as_mut()?;
        if let Some(deadline) = plan.open_at {
            // A wake only redraws. A cancelled or superseded preview can
            // never open a pane when an earlier wake arrives.
            if self.menu.is_some() || !w.is_window_active() || self.input.read(cx).composing() {
                plan.open_at = None;
            } else if self.motion.now >= deadline {
                self.place_pane();
                return None;
            } else {
                self.wake.within(deadline - self.motion.now, cx);
            }
        }
        if plan.slide.shown.is_none()
            && let Some(pointer) = &plan.pointer
            && pointer.moving(self.motion.now)
        {
            w.request_animation_frame();
            return None;
        }
        if plan.slide.advance(
            plan.target,
            self.motion.now,
            self.app.preferences.reduce_motion,
        ) {
            w.request_animation_frame();
        }
        Some(plan.measure(&self.app.folders, width, height, shelf))
    }

    fn place_tab(&mut self) {
        if let Some(plan) = self.placement.take() {
            self.close_fields();
            self.apply(Action::NewTab(plan.source));
            self.begin_handoff(plan.source, plan);
        }
    }

    fn place_pane(&mut self) {
        if let Some(plan) = self.placement.take() {
            self.prepare_split();
            let pane = self
                .app
                .folders
                .place(plan.source, plan.target.pane, plan.target.edge);
            self.begin_handoff(pane, plan);
            self.refresh_picker();
        }
    }

    pub(super) fn refresh_picker(&mut self) {
        self.app.reload_hosts();
        if self.view.tailnet {
            self.app.reload_devices();
        }
        self.view.focus_address = Focus::Take;
    }

    /// Keep the native editor alive across the transition, including its
    /// selection and any marked text from the platform input method.
    pub(super) fn type_in_pane(&mut self, text: String) {
        if text.is_empty() || self.placement.is_none() {
            return;
        }
        self.place_pane();
        let tab = self.app.folders.front_mut(self.app.folders.active);
        tab.ask.address = text;
        self.editing = Some(Field::Address(tab.id));
        self.view.focus_address = Focus::Leave;
    }

    pub(super) fn placement_key(
        &mut self,
        e: &KeyDownEvent,
        command: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(plan) = &mut self.placement else {
            return false;
        };
        if e.is_held {
            return false;
        }
        plan.open_at = None;
        match e.keystroke.key.as_str() {
            "escape" => self.placement = None,
            "w" if command => self.placement = None,
            "tab" => self.place_tab(),
            "t" if command => self.place_tab(),
            "enter" => self.place_pane(),
            "backspace" => {
                plan.undo();
            }
            "left" => plan.steer(Direction::Left),
            "right" => plan.steer(Direction::Right),
            "up" => plan.steer(Direction::Up),
            "down" => plan.steer(Direction::Down),
            "v" if command => {
                if let Some(item) = cx.read_from_clipboard() {
                    self.input.update(cx, |input, cx| input.paste(item, w, cx));
                }
            }
            "f10" => {
                let Some(r) = plan.slot else {
                    return false;
                };
                let pos = point(px(r.x + r.width * 0.5), px(r.y + r.height * 0.5));
                self.open_menu(Menu::Placement, pos);
            }
            _ => return false,
        }
        true
    }
}
