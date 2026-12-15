use super::{ROW_INSET, metric, workspace};

/// Keep the usual laptop spacing until there's room to center the page in the window.
const SIDEBAR_CLEARANCE: f32 = 176.;

/// Coordinates relative to the workspace, shared by the fixed header and scroll area.
pub(super) struct Column {
    pub width: f32,
    pub inset: f32,
    pub header_height: f32,
}

impl Column {
    pub fn new(window: f32, shelf: f32) -> Self {
        // Use the window for the preferred width so toggling the sidebar
        // doesn't rewrap settings unless the remaining space requires it.
        let room = window - shelf;
        let space = ((room - 480.) / 120.).clamp(0., 1.);
        let margin = (16. + 16. * space).round();
        let width = (window * 0.55)
            .round()
            .clamp(684., 800.)
            .min(room - 2. * margin)
            // Keep scrolling rows clear of Back without shifting the column off center.
            .min(window - 2. * (workspace::CORNER_CLEARANCE + ROW_INSET));

        // Keep the page stationary if the sidebar fits in the left margin.
        // Otherwise let it push the page at most halfway across its own width.
        let centered = (window - width) / 2.;
        let push = (metric::SIDEBAR + SIDEBAR_CLEARANCE - centered).clamp(0., metric::SIDEBAR / 2.);
        let left = centered + push * (shelf / metric::SIDEBAR);
        Self {
            width,
            inset: (left - shelf).round(),
            header_height: (54. + 22. * space).round(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::WITH_SHELF;
    use super::*;

    #[test]
    fn resizing_preserves_readable_margins() {
        for pixels in 390..=4096 {
            let window = pixels as f32;
            let closed = Column::new(window, 0.);
            assert!(closed.inset - ROW_INSET >= workspace::CORNER_CLEARANCE);
            assert!((window - closed.width - 2. * closed.inset).abs() <= 1.);
            if window >= WITH_SHELF {
                let open = Column::new(window, metric::SIDEBAR);
                let left = metric::SIDEBAR + open.inset;
                let right = window - left - open.width;
                // Between the window center and the center of the available space.
                assert!(open.inset >= 16. && open.inset <= right + 1.);
                assert!(left + 1. >= right);
                let next = Column::new(window + 1., metric::SIDEBAR);
                assert!((next.inset - open.inset).abs() <= 1.);
                assert!((next.width - open.width).abs() <= 1.);
            }
        }
    }

    #[test]
    fn wide_pages_stay_centered_throughout_sidebar_motion() {
        for window in [1600., 1920., 2560., 3440., 3840.] {
            for step in 0..=16 {
                let shelf = metric::SIDEBAR * step as f32 / 16.;
                let column = Column::new(window, shelf);
                assert_eq!(column.width, 800.);
                assert_eq!(shelf + column.inset + column.width / 2., window / 2.);
            }
        }
    }
}
