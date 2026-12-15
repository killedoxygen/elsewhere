//! The keys, grouped by what you are doing. Use arrows or type to choose in menus
use super::*;
use kit::caps;

const MOVING: &[(&str, &str)] = &[
    ("↑ ↓", "Select next or previous"),
    ("⇧ ↑", "Extend the selection"),
    ("Ctrl A", "Select everything"),
    ("↵", "Open"),
    ("Alt ↑", "Up one folder (also Backspace)"),
    ("Alt ←", "Back, and → forward"),
    ("Alt ↓", "The folders beside this one"),
    ("Tab", "Next pane"),
    ("Ctrl L", "Go to a folder"),
    ("a–z", "Jump to a name"),
    ("Ctrl ⇧ H", "Show grouped SSH aliases"),
    ("Ctrl I", "Show connection addresses"),
];

const FOLDERS: &[(&str, &str)] = &[
    ("Alt 1", "to 9 bring a folder forward"),
    ("Ctrl T", "Place a pane with arrows"),
    ("Ctrl ⇧ T", "New tab in this pane"),
    ("Ctrl \\", "Split right, add ⇧ to split down"),
    ("Ctrl ⇧ M", "Maximize or restore pane"),
    ("Ctrl K", "New tab in the other pane"),
    ("Ctrl W", "Close this folder"),
    ("Ctrl B", "The shelf"),
    ("Ctrl ,", "Settings"),
    ("Ctrl 1", "to 4 change the view"),
    ("Ctrl H", "Hidden files"),
    ("Ctrl F", "Filter, and ⇧ to look below"),
    ("Ctrl R", "Refresh"),
    ("F10", "Workspace menus"),
    ("⇧ F10", "Selection menu"),
    ("Ctrl ⇧ F10", "Folder menu"),
];

const FILES: &[(&str, &str)] = &[
    ("Ctrl ↵", "Send to another pane"),
    ("Space", "Preview"),
    ("⇧ Space", "Both versions"),
    ("Ctrl E", "Edit in your editor"),
    ("F2", "Rename"),
    ("Ctrl C", "Copy, X cut, V paste"),
    ("Ctrl D", "Duplicate"),
    ("Del", "Delete"),
    ("Ctrl I", "Info and permissions"),
    ("Ctrl ⇧ S", "Compare"),
    ("Ctrl J", "Transfers"),
    ("Ctrl ⇧ J", "Review next transfer or edit"),
    ("Ctrl .", "Pause, or carry on"),
];

impl Desktop {
    pub(super) fn keys_sheet(&self) -> Div {
        let p = self.palette;
        let column = |title: &'static str, keys: &'static [(&'static str, &'static str)]| {
            let mut list = col()
                .flex_1()
                .min_w(px(240.))
                .child(row().h(px(24.)).child(caption(title, p)));
            for (keys, what) in keys {
                list = list.child(
                    row()
                        .h(px(metric::ROW))
                        .gap(px(8.))
                        .child(caps(keys, p).w(px(92.)))
                        .child(word(*what)),
                );
            }
            list
        };
        col()
            .gap(px(12.))
            .child(self.sentence("Keys", "Use arrows or type to choose in menus"))
            .child(
                div()
                    .id("keys")
                    .max_h(px(self.layout.height - 120.))
                    .overflow_y_scroll()
                    .child(
                        row()
                            .items_start()
                            .flex_wrap()
                            .gap_x(px(34.))
                            .gap_y(px(16.))
                            .child(column("Moving around", MOVING))
                            .child(column("Folders", FOLDERS))
                            .child(column("Files", FILES)),
                    ),
            )
    }
}
