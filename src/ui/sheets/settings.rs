//! The keys, grouped by what you are doing. Everything can be done without the pointer.
use super::*;
use kit::cap;

const MOVING: &[(&str, &str)] = &[
    ("↑ ↓", "Select next or previous"),
    ("⇧ ↑", "Extend the selection"),
    ("Ctrl A", "Select everything"),
    ("↵", "Open"),
    ("Alt ↑", "The folder above"),
    ("Alt ←", "Back, and → forward"),
    ("Alt ↓", "The folders beside this one"),
    ("Tab", "Cross the seam"),
    ("Ctrl L", "Go to a folder"),
    ("a–z", "Jump to a name"),
];

const FOLDERS: &[(&str, &str)] = &[
    ("Alt 1", "to 9 bring a folder forward"),
    ("Ctrl T", "New folder behind"),
    ("Ctrl K", "New folder across the seam"),
    ("Ctrl W", "Close this folder"),
    ("Ctrl B", "The shelf"),
    ("Ctrl 1", "to 4 change the view"),
    ("Ctrl H", "Hidden files"),
    ("Ctrl F", "Filter, and ⇧ to look below"),
    ("Ctrl R", "Refresh"),
];

const FILES: &[(&str, &str)] = &[
    ("Ctrl ↵", "Send across the seam"),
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
                let mut caps = row().w(px(92.)).flex_none().gap(px(4.));
                for key in keys.split_whitespace() {
                    caps = caps.child(cap(
                        if cfg!(target_os = "macos") && key == "Ctrl" {
                            "⌘"
                        } else {
                            key
                        },
                        p,
                    ));
                }
                list = list.child(
                    row()
                        .h(px(metric::ROW))
                        .gap(px(8.))
                        .child(caps)
                        .child(word(*what)),
                );
            }
            list
        };
        col()
            .gap(px(12.))
            .child(self.sentence("Keys", "Everything can be done without the pointer."))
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
