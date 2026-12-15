//! A tab always keeps its address below the rail. In short tiles the gaps
//! tighten so the list can still show several destinations.
use super::{Desktop, PaneId, RAIL, metric};
use gpui::{Pixels, Point, point, px};

pub(super) const TITLE_HEIGHT: f32 = 28.;
pub(super) const TITLE_GAP: f32 = 10.;
const TAB_FIELD_MAX: f32 = 512.;
pub(super) const FIELD_INSET: f32 = 2.;

pub(super) struct PickerLayout {
    pub welcome: bool,
    pub width: f32,
    pub inset: f32,
    pub top: f32,
    pub field_height: f32,
    pub list_gap: f32,
    pub group_gap: f32,
}

impl PickerLayout {
    fn new(width: f32, height: f32, welcome: bool) -> Self {
        if welcome {
            let field = (width - 32.).min(562.);
            return Self {
                welcome,
                width: field,
                inset: (width - field) / 2.,
                top: if height >= 520. { 38. } else { 14. },
                field_height: metric::ADDRESS,
                list_gap: 8.,
                group_gap: 12.,
            };
        }
        // At either end of the range the caption and first destination
        // share baselines with the file rows across the seam.
        let space = ((height - 300.) / 240.).clamp(0., 1.);
        Self {
            welcome,
            // End the field and the section controls on the same axis.
            width: (width - 2. * metric::INSET).clamp(0., TAB_FIELD_MAX + 2. * FIELD_INSET),
            inset: metric::INSET,
            top: 2. + (10. * space).round(),
            field_height: metric::ROW + (4. * space).round(),
            list_gap: (14. * space).round(),
            group_gap: 8. + (8. * space).round(),
        }
    }

    pub(super) fn field_bottom(&self) -> f32 {
        let heading = if self.welcome {
            TITLE_HEIGHT + TITLE_GAP
        } else {
            0.
        };
        self.top + heading + self.field_height
    }
}

impl Desktop {
    pub(super) fn picker_layout(&self, side: PaneId) -> PickerLayout {
        let rect = self.layout.rect(side);
        PickerLayout::new(rect.width, rect.height, self.app.folders.empty())
    }

    pub(in crate::ui) fn picker_gutter(&self, side: PaneId) -> f32 {
        let page = self.picker_layout(side);
        self.layout.pane(side) - page.width - page.inset
    }

    /// Keep the protocol chooser just below the address field in any tile.
    pub(in crate::ui) fn protocol_anchor(&self) -> Point<Pixels> {
        let side = self.app.folders.active;
        let page = self.picker_layout(side);
        point(
            px(self.layout.left_of(side) + page.inset),
            px(self.layout.top(side) + RAIL + page.field_bottom() + 4.),
        )
    }
}
