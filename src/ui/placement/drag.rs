//! Click for a tab, drag for a split. The hit regions stay in the original
//! pane's coordinates even as it makes room for the preview.
use super::*;
use std::{cell::Cell, time::Instant};

/// The grip is already in the top drop zone. Let a pointer travelling
/// across it reach the intended edge before reflowing the file list.
/// Release always uses the actual position, even before the first frame.
pub(super) struct Pointer {
    at: Point<Pixels>,
    since: Instant,
}

impl Pointer {
    pub(super) fn moving(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.since) < Duration::from_millis(65)
    }
}

pub(in crate::ui) struct PaneDrag {
    owner: EntityId,
    source: PaneId,
    grip: Cell<Point<Pixels>>,
}

impl Desktop {
    pub(in crate::ui) fn draggable_add(
        &self,
        button: Stateful<Div>,
        source: PaneId,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let drag = PaneDrag {
            owner: cx.entity_id(),
            source,
            grip: Cell::default(),
        };
        let entity = cx.weak_entity();
        button.on_drag(drag, move |drag, offset, w, cx| {
            // Leave room to pick up the key without triggering the upper
            // corner. A fast flick can start and finish in one move event.
            let half = px(metric::CONTROL / 2.);
            drag.grip
                .set(w.mouse_position() - offset + point(half, half));
            let _ = entity.update(cx, |d, cx| {
                if d.aim(drag, w.mouse_position(), cx) {
                    cx.notify();
                }
            });
            cx.new(|_| EmptyView)
        })
    }

    pub(in crate::ui) fn drag_pane(
        &mut self,
        event: &DragMoveEvent<PaneDrag>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.aim(event.drag(cx), event.event.position, cx) {
            cx.notify();
        }
    }

    fn aim(&mut self, drag: &PaneDrag, at: Point<Pixels>, cx: &Context<Self>) -> bool {
        if drag.owner != cx.entity_id() {
            return false;
        }
        let panes = self
            .placement
            .as_ref()
            .map_or(&self.layout.panes, |p| &p.panes);
        let target = Target::at(panes, at.x.into(), at.y.into());
        let Some(target) =
            target.filter(|_| (at - drag.grip.get()).magnitude() >= f64::from(metric::CONTROL))
        else {
            return self.placement.take().is_some();
        };
        if self.placement.is_none() {
            if self.view.dialog.is_some()
                || self.shown_login().is_some()
                || !self.app.folders.panes().contains(&drag.source)
            {
                return false;
            }
            self.start_placement(drag.source);
        }
        let Some(plan) = &mut self.placement else {
            return false;
        };
        let changed = plan.pointer.is_none() || plan.target != target;
        if plan
            .pointer
            .as_ref()
            .is_none_or(|p| (p.at - at).magnitude() > 8.)
        {
            plan.pointer = Some(Pointer {
                at,
                since: Instant::now(),
            });
        }
        plan.target = target;
        changed
    }

    pub(in crate::ui) fn drop_pane(
        &mut self,
        drag: &PaneDrag,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if drag.owner == cx.entity_id() {
            self.aim(drag, w.mouse_position(), cx);
            self.place_pane();
            cx.notify();
        }
    }
}
