//! Interactions between panes. A drag supplies its own destination. Only
//! keyboard and menu commands need to resolve the opposite pane.
use super::*;
use engine::transfer::Node;
use explorer::{
    Kind, Location,
    view::{Destination, Dropped, Key},
};

fn verb(local: bool, destination_local: bool) -> &'static str {
    match (local, destination_local) {
        (true, false) => "Upload",
        (false, true) => "Download",
        _ => "Copy",
    }
}

impl Desktop {
    pub(in crate::ui) fn resize(&mut self, pane: PaneId, value: f32) {
        if let Some(Tile::Split { fraction, .. }) = self.app.folders.tree.boundary(pane) {
            *fraction = value;
        }
    }

    pub(super) fn divider(&self, drag: Divider, cx: &Context<Self>) -> impl IntoElement + use<> {
        let area = drag.area;
        let lit = self.resizing.is_some_and(|d| d.pane == drag.pane);
        let line = div().bg(if lit {
            self.palette.ink_4
        } else {
            self.palette.line
        });
        let handle = div().absolute().flex().justify_center().items_center();
        let handle = match drag.axis {
            Axis::Columns => handle
                .left(px(drag.offset - 3.))
                .w(px(6.))
                .top(px(area.y))
                .h(px(area.height))
                .cursor(CursorStyle::ResizeLeftRight)
                .child(line.w(px(1.)).h_full()),
            Axis::Rows => handle
                .top(px(drag.offset - 3.))
                .h(px(6.))
                .left(px(area.x))
                .w(px(area.width))
                .cursor(CursorStyle::ResizeUpDown)
                .child(line.h(px(1.)).w_full()),
        };
        handle.on_mouse_down(
            MouseButton::Left,
            cx.listener(move |d, e: &MouseDownEvent, _, cx| {
                if e.click_count > 1 {
                    d.resize(drag.pane, 0.5);
                    d.resizing = None;
                } else {
                    d.resizing = Some(drag);
                }
                cx.stop_propagation();
                cx.notify();
            }),
        )
    }

    pub(super) fn accepts_drop(&self, id: TabId) -> bool {
        self.placement.is_none()
            && self.settings.is_none()
            && self.app.stage(id) == Stage::Open
            && !self.comparing()
            && !self.searching(id)
            && self.view.dialog.is_none()
            && self.shown_login().is_none()
    }

    /// A drop names exactly one destination, independently of keyboard focus,
    /// extra destinations chosen for Ctrl+Enter, and other running transfers.
    pub(super) fn drop_files(&mut self, key: Key, files: Dropped, onto: Destination, moving: bool) {
        if !self.accepts_drop(key) {
            return;
        }
        let Some(tab) = self.app.folders.tab(key) else {
            return;
        };
        let folder = match onto {
            Destination::Folder => tab.node(),
            // Local shortcuts and drives work even in an all-remote workspace.
            Destination::Path(Location::Local(path)) => Some(Node::Local(path)),
            Destination::Path(path) => tab.node_at(path),
        };
        let Some(folder) = folder else { return };
        if let Node::Local(path) = &folder
            && self
                .volumes
                .ejecting
                .as_ref()
                .is_some_and(|root| path.starts_with(root))
        {
            return self.app.notice("This drive is being ejected.");
        }
        let items = match files {
            Dropped::External(paths) => {
                if moving || paths.iter().any(|p| !p.is_absolute()) {
                    return;
                }
                paths
                    .into_iter()
                    .map(|p| (Node::Local(p), Kind::File))
                    .collect()
            }
            Dropped::Rows { from, root, items } => {
                let Some(source) = self.app.folders.tab(from) else {
                    return;
                };
                if !self.app.folders.is_front(from)
                    || !self.accepts_drop(from)
                    || source.folder.path != root
                {
                    return;
                }
                let mut sources = Vec::with_capacity(items.len());
                for (path, kind) in items {
                    let Some(file) = source.node_at(path) else {
                        return;
                    };
                    sources.push((file, kind));
                }
                sources
            }
        };
        self.apply(Action::Drop {
            items,
            folder,
            moving,
        });
    }

    /// Include the folder as well as the machine, particularly when several
    /// tabs point to the same host. Only the first two need a label.
    pub(in crate::ui) fn receivers(&self, from: PaneId) -> String {
        let mut tabs = self
            .app
            .folders
            .targets(from)
            .into_iter()
            .filter(|tab| self.app.stage(tab.id) == Stage::Open);
        let Some(first) = tabs.next() else {
            return String::new();
        };
        let name = self.tab_name(first);
        let Some(second) = tabs.next() else {
            return name;
        };
        let total = 2 + tabs.count();
        if total == 2 {
            format!("{name} and {}", self.tab_name(second))
        } else {
            format!("{name} and {} more", total - 1)
        }
    }

    /// A verb always names the operation, including in single-pane mode
    /// where pointing left or right would imply an invisible destination.
    pub(in crate::ui) fn send_verb(&self, from: PaneId) -> Option<&'static str> {
        let app = &self.app;
        if app.pane(from).selected.is_empty()
            || self.comparing()
            || [from, app.folders.other(from)?].iter().any(|&s| {
                !app.listing(s) || app.pane(s).loading || self.searching(app.folders.front(s).id)
            })
        {
            return None;
        }
        let source = app.folders.front(from);
        let target = app
            .folders
            .targets(from)
            .into_iter()
            .find(|tab| app.stage(tab.id) == Stage::Open)?;
        Some(verb(source.is_here(), target.is_here()))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn operation_follows_the_machines_not_the_side() {
        assert_eq!(super::verb(true, false), "Upload");
        assert_eq!(super::verb(false, true), "Download");
        assert_eq!(super::verb(true, true), "Copy");
        assert_eq!(super::verb(false, false), "Copy");
    }
}
