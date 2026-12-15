//! Commit the model and focus the real editor immediately. Only the paint
//! lingers: the add key presses in, then the tab and picker come through.
use super::*;
use kit::motion::settle;
use std::time::Instant;

const DURATION: f32 = 0.19;

pub(in crate::ui) struct Handoff {
    pane: PaneId,
    tab: TabId,
    start: Instant,
    progress: f32,
    // If Return beats the preview, finish opening the very same seam.
    seam: Option<(PaneId, f32)>,
    mark: f32,
    // Tab returns to the original stack. Fade just the discarded preview,
    // never paint over the entire existing pane.
    dismissed: Option<Rect>,
}

impl Handoff {
    pub(in crate::ui) fn controls(&self) -> f32 {
        settle((self.progress - 0.46) / 0.54)
    }

    fn amount(&self) -> f32 {
        settle((self.progress - 0.13) / 0.87)
    }
}

impl Desktop {
    pub(super) fn begin_handoff(&mut self, pane: PaneId, plan: Placement) {
        if self.app.preferences.reduce_motion {
            return;
        }
        let shown = plan.slide.shown == Some(plan.target);
        let dismissed = if pane == plan.source { plan.slot } else { None };
        let mark = if shown { plan.slide.progress } else { 0. };
        let seam = (pane != plan.source && mark < 1.).then_some((plan.target.pane, mark));
        self.handoff = Some(Handoff {
            pane,
            tab: self.app.folders.front(pane).id,
            start: Instant::now(),
            progress: 0.,
            seam,
            mark,
            dismissed,
        });
    }

    pub(in crate::ui) fn advance_handoff(&mut self, w: &Window, snap: bool) {
        let Some(h) = &mut self.handoff else { return };
        let active = self.app.folders.active;
        h.progress = self.motion.now.duration_since(h.start).as_secs_f32() / DURATION;
        if snap
            || h.progress >= 1.
            || h.pane != active
            || h.tab != self.app.folders.front(active).id
            || self.app.stage(h.tab) != Stage::Asking
            || self.menu.is_some()
            || self.view.dialog.is_some()
        {
            self.handoff = None;
            return;
        }
        if !self.layout.compact
            && let Some((from, amount)) = h.seam
        {
            let open = amount + (1. - amount) * settle(h.progress * 1.6);
            self.layout.unfold(from, h.pane, open);
        }
        w.request_animation_frame();
    }

    pub(in crate::ui) fn handoff_view(&self) -> Option<Div> {
        let h = self.handoff.as_ref()?;
        let p = self.palette;
        let r = h.dismissed.unwrap_or_else(|| self.layout.rect(h.pane));
        let press = settle(h.progress * 1.7);
        // No hitbox on this layer. Typing, clicking or changing tabs can
        // interrupt the transition at any point.
        Some(
            view::bounds(r)
                .bg(Rgba {
                    a: 1. - h.amount(),
                    ..face::paper(p)
                })
                .when(press < 1., |s| {
                    s.child(face::chip(p, 1. - 0.14 * press).opacity(h.mark * (1. - press)))
                }),
        )
    }
}
