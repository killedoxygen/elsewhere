//! Motion that spans several parts of the window. All positions are sampled
//! together, before laying out either pane. No timers belong to individual rows.
use super::*;
use explorer::folder::Mode;
use kit::motion::{CONTROL, Response, settle};
use std::time::Instant;

pub(super) const SLIDE: SpringConfig = SpringConfig::new(1156., 68., 1.);
const OPEN: Duration = Duration::from_millis(130);

const LAND: Duration = Duration::from_millis(650);
const SAMPLE: Duration = Duration::from_millis(100);
pub(super) const SLOW: Duration = Duration::from_millis(800);

fn next_status(age: Duration) -> Option<Duration> {
    SLOW.checked_sub(age).filter(|delay| !delay.is_zero())
}

pub(super) struct Motion {
    pub now: Instant,
    pub update_slide: Response,
    shelf: Response,
    in_settings: bool,
    veil: Response,
    panes: HashMap<PaneId, Pane>,
}

/// The timestamp changes when we navigate, but stays put on a background
/// refresh. A hidden listing (search, comparison, connection) has no body.
#[derive(Clone, Copy, PartialEq)]
struct Listing {
    mode: Mode,
    opened: Option<Instant>,
}

#[derive(Default)]
struct Pane {
    front: Option<TabId>,

    body: Option<Listing>,
    changed: Option<Instant>,
}

fn elapsed(now: Instant, since: Option<Instant>, duration: Duration) -> f32 {
    since.map_or(1., |at| {
        (now.duration_since(at).as_secs_f32() / duration.as_secs_f32()).min(1.)
    })
}

impl Pane {
    fn update(&mut self, now: Instant, id: TabId, body: Option<Listing>, reduced: bool) -> bool {
        // A tab already has its own contents. Only fade a navigation
        // within the same visible listing, never a tab or page switch.
        if self.front.replace(id) != Some(id) || self.body.is_none() || reduced {
            self.changed = None;
        } else if self.body != body {
            self.changed = body.map(|_| now);
        }
        self.body = body;
        elapsed(now, self.changed, OPEN) < 1.
    }
}

impl Motion {
    pub fn new() -> Self {
        Self {
            now: Instant::now(),
            update_slide: Response::default(),
            shelf: Response::default(),
            in_settings: false,
            veil: Response::default(),
            panes: Default::default(),
        }
    }

    pub fn veil(&self) -> f32 {
        self.veil.value()
    }

    pub fn opacity(&self, side: PaneId) -> f32 {
        let t = elapsed(
            self.now,
            self.panes.get(&side).and_then(|p| p.changed),
            OPEN,
        );
        0.74 + 0.26 * settle(t)
    }

    /// Hold the completed fill briefly before returning the row to normal.
    pub fn arrival(&self, at: Instant) -> f32 {
        let t = elapsed(self.now, Some(at), LAND);
        1. - settle((t - 0.15) / 0.85)
    }
}

impl Desktop {
    pub(super) fn arrange(&mut self, w: &Window, cx: &mut Context<Self>) {
        self.motion.now = Instant::now();
        let size = w.viewport_size();
        let (width, height) = (f32::from(size.width), f32::from(size.height));
        let prefs = &self.app.preferences;
        cx.set_reduce_motion(prefs.reduce_motion);
        // Direct manipulation always wins, including crossing a breakpoint.
        // Mount the destination at its final width. Only explicit shelf
        // toggles should reflow a visible page.
        let page_changed = self.motion.in_settings != self.settings.is_some();
        self.motion.in_settings = self.settings.is_some();
        let snap = page_changed
            || prefs.reduce_motion
            || self.resizing.is_some()
            || self.column_drag.is_some()
            || width != self.layout.width
            || height != self.layout.height;
        let show = match &self.settings {
            Some(page) => page.shelf && width >= settings::WITH_SHELF,
            None => prefs.shelf && width >= metric::SIDEBAR_FROM,
        };
        if self
            .motion
            .shelf
            .advance(self.motion.now, f32::from(show), SLIDE, snap)
        {
            w.request_animation_frame();
        }
        let shelf = (self.motion.shelf.value() * metric::SIDEBAR).round();
        // The transfer list moves between the shelf and popover only once.
        // Never mount two interactive copies during the closing frames.
        self.view.shelf = shelf > 0.;
        if !cx.has_active_drag()
            && self
                .placement
                .as_ref()
                .is_some_and(placement::Placement::dragging)
        {
            self.placement = None;
        }
        if let Some(layout) = self.preview_layout(width, height, shelf, w, cx) {
            self.layout = layout;
            return;
        }
        let folders = &self.app.folders;
        let compare;
        let tree = if self.comparing() {
            let [a, b] = folders.pair();
            compare = Tile::Split {
                axis: Axis::Columns,
                fraction: 0.5,
                children: Box::new([Tile::Pane(a), Tile::Pane(b)]),
            };
            &compare
        } else {
            &folders.tree
        };
        if !folders.multiple() {
            self.view.zoom = false;
        }
        self.layout = Layout::new(
            width,
            height,
            shelf,
            tree,
            folders.active,
            self.view.zoom && !self.comparing(),
        );
        self.advance_handoff(w, snap);
    }

    pub(super) fn update_motion(&mut self, w: &Window, cx: &mut Context<Self>) {
        if self.app.jobs.running().len() > 0 {
            self.wake.within(SAMPLE, cx);
        }
        let now = self.motion.now;
        let reduced = cx.reduce_motion();
        let modal = self.app.stray_login().is_some() || self.view.dialog.is_some();
        let mut moving = self
            .motion
            .veil
            .advance(now, f32::from(modal), CONTROL, reduced);
        let comparing = self.comparing();
        self.motion
            .panes
            .retain(|pane, _| self.layout.panes.iter().any(|(p, _)| p == pane));
        for &(side, _) in &self.layout.panes {
            if !self.visible(side) {
                continue;
            }
            let tab = self.app.folders.front(side);
            let id = tab.id;
            // One wake for slow connections. The worker signals every other change.
            if self.app.connecting()
                && let Some(started) = tab.ask.started
                && self.app.login(id).is_none()
                && !comparing
                && let Some(delay) = next_status(now.duration_since(started))
            {
                self.wake.within(delay, cx);
            }
            let listed = !comparing
                && !self.searching(id)
                && matches!(self.app.stage(id), Stage::Open | Stage::Lost);
            let body = (listed && tab.folder.rows() <= 2000).then(|| Listing {
                mode: tab.folder.mode(),
                opened: tab.opened,
            });
            moving |= self
                .motion
                .panes
                .entry(side)
                .or_default()
                .update(now, id, body, reduced);
            let tab = self.app.folders.front_mut(side);
            tab.arrivals
                .retain(|(_, at)| !reduced && now.duration_since(*at) < LAND);
            moving |= listed && !tab.arrivals.is_empty();
            if listed && let Some(left) = self.states[&id].typing_left() {
                self.wake.within(left, cx);
            }
        }
        if moving {
            w.request_animation_frame();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Duration, Instant, Listing, Mode, OPEN, Pane, Response, SAMPLE, SLIDE, SLOW, next_status,
    };

    #[test]
    fn connection_status_wakes_once_and_never_polls() {
        assert_eq!(next_status(Duration::ZERO), Some(SLOW));
        assert_eq!(next_status(SLOW - SAMPLE), Some(SAMPLE));
        assert_eq!(next_status(SLOW), None);
        assert_eq!(next_status(SLOW + SAMPLE), None);
    }

    #[test]
    fn only_navigation_within_the_same_tab_fades() {
        let now = Instant::now();
        let body = Some(Listing {
            mode: Mode::List,
            opened: Some(now),
        });
        let mut pane = Pane::default();
        assert!(!pane.update(now, 1, body, false));
        let body = Some(Listing {
            mode: Mode::List,
            opened: Some(now + OPEN),
        });
        assert!(pane.update(now, 1, body, false));
        assert!(!pane.update(now + OPEN, 1, body, false));
        assert!(!pane.update(now + OPEN, 2, body, false));
        assert!(!pane.update(now + OPEN, 2, body, true));
        assert!(!pane.update(now + OPEN, 2, body, false));
        assert!(!pane.update(now + OPEN, 2, None, false));
        assert!(!pane.update(now + OPEN, 2, body, false));
    }

    #[test]
    fn shelf_and_update_button_stay_in_bounds_through_repeated_reversals() {
        let now = Instant::now();
        let mut x = Response::default();
        for frame in 0..100 {
            let time = now + Duration::from_millis(frame * 8);
            let target = f32::from(matches!(frame, 1..=12 | 16..=21 | 23..));
            let moving = x.advance(time, target, SLIDE, false);
            assert!((0.0..=1.0).contains(&x.value()));
            if frame > 60 {
                assert!(!moving);
                assert_eq!(x.value(), 1.);
            }
        }
    }
}
