//! Interactions between panes. A drag supplies its own destination. Only
//! keyboard and menu commands need to resolve the opposite pane.
use super::*;
use engine::transfer::Node;
use explorer::{
    Kind,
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
    /// The seam can be dragged to give one folder more room. It shows only while it moves.
    pub(super) fn divider(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let l = self.layout;
        let p = self.palette;
        row()
            .absolute()
            .left(px(l.seam - 3.))
            .w(px(6.))
            .top(px(RAIL + metric::CAPTIONS))
            .bottom_0()
            .justify_center()
            .cursor(CursorStyle::ResizeLeftRight)
            .child(
                div()
                    .w(px(1.))
                    .h_full()
                    .bg(if self.resizing { p.ink_4 } else { p.line }),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|d, e: &MouseDownEvent, _, cx| {
                    if e.click_count > 1 {
                        d.view.split = None;
                        d.resizing = false;
                    } else {
                        d.resizing = true;
                    }
                    cx.stop_propagation();
                    cx.notify()
                }),
            )
    }

    pub(super) fn accepts_drop(&self, id: TabId) -> bool {
        self.app.stage(id) == Stage::Open
            && !self.comparing()
            && !self.searching(id)
            && self.view.dialog.is_none()
            && self.shown_login().is_none()
    }

    /// A drop names exactly one destination, independently of keyboard focus,
    /// extra destinations chosen for Ctrl+Enter, and other running transfers.
    pub(super) fn drop_files(&mut self, key: Key, files: Dropped, onto: Destination) {
        if !self.accepts_drop(key) {
            return;
        }
        let Some(tab) = self.app.folders.tab(key) else {
            return;
        };
        let to = match onto {
            Destination::Folder => tab.node(),
            Destination::Row(row) => self.node_of(key, row),
            Destination::Column(path) => {
                Some(Node::from_location(&path, tab.host().unwrap_or_default()))
            }
        };
        let Some(to) = to else { return };
        match files {
            Dropped::External(paths) => self.apply(Action::Drop(paths, to)),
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
                let host = source.host().unwrap_or_default();
                let mut copies = Vec::with_capacity(items.len());
                for (path, kind) in items {
                    let file = Node::from_location(&path, host);
                    if file == to || (kind == Kind::Folder && to.within(&file)) {
                        return self.app.notice("A folder can’t be copied into itself.");
                    }
                    if file.parent() != to {
                        copies.push((file, kind));
                    }
                }
                if !copies.is_empty() {
                    self.apply(Action::SendTo(copies, to));
                }
            }
        }
    }

    /// Include the folder as well as the machine, particularly when several
    /// tabs point to the same host. Only the first two need a label.
    pub(in crate::ui) fn receivers(&self, from: Side) -> String {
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
    pub(in crate::ui) fn send_verb(&self, from: Side) -> Option<&'static str> {
        let app = &self.app;
        if app.pane(from).selected.is_empty()
            || self.comparing()
            || [from, from.opposite()].iter().any(|&s| {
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
