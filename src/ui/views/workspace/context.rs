//! An open selection is a two-sided preview. Show the version already at
//! the destination even if it is outside the viewport or a filter hides it.
use super::*;
use crate::files::Entry;
use std::sync::{Arc, Weak};

/// Only the listing and the exact selected name affect the lookup. Scrolling,
/// progress frames and moving the splitter must never scan the directory.
#[derive(Default)]
pub(in crate::ui) struct Destination {
    listing: Weak<Vec<Entry>>,
    name: String,
    index: Option<usize>,
}

impl Destination {
    fn lookup<'a>(&mut self, entries: &'a Arc<Vec<Entry>>, name: &str) -> Option<&'a Entry> {
        if self.name != name || self.listing.as_ptr() != Arc::as_ptr(entries) {
            self.listing = Arc::downgrade(entries);
            self.name = name.to_owned();
            self.index = entries.iter().position(|e| e.name == name);
        }
        self.index.map(|i| &entries[i])
    }
}

fn description(e: &Entry) -> String {
    let kind = match e.kind {
        Kind::File => format::bytes(e.size),
        Kind::Folder => "Folder".into(),
        Kind::Link => "Link".into(),
        Kind::Other => "Other".into(),
    };
    format!("{kind}    {}", format::date(e.modified))
}

impl Desktop {
    pub(in crate::ui::views) fn view_both(&mut self) {
        let source = self.app.active;
        let Some(a) = self
            .app
            .pane(source)
            .selection()
            .next()
            .filter(|e| e.kind == Kind::File)
        else {
            return;
        };
        let Some(b) = self
            .destination
            .lookup(&self.app.pane(source.opposite()).entries, &a.name)
            .filter(|e| e.kind == Kind::File)
        else {
            return self
                .app
                .notice("No file with this name in the other folder.");
        };
        let mut files = [a.clone(), b.clone()];
        if source == Side::Remote {
            files.swap(0, 1)
        }
        self.app.preview_versions(files);
    }

    pub(super) fn selection_strip(&mut self, side: Side, cx: &Context<Self>) -> Option<Div> {
        let p = self.palette;
        let active = self.app.active;
        let source = self.app.pane(active);
        let count = source.selected.len();
        if count == 0 {
            return None;
        }
        let item = (count == 1).then(|| source.selection().next()).flatten();
        let other = active.opposite();
        let target = self.app.pane(other);
        let upload = active == Side::Local;
        let single = self.layout.compact;
        let from = side == active && !single || !self.connected();
        let icon = item.map_or(Icon::FileObject, |e| {
            if e.kind == Kind::Folder && upload {
                Icon::LocalFolder
            } else {
                Icon::for_entry(&e.name, e.kind)
            }
        });
        let mut line = row()
            .w_full()
            .h(px(if self.layout.height < 500. { 48. } else { 60. }))
            .flex_none()
            .gap(px(8.))
            .px(px(13.))
            .rounded_b(px(13.))
            .border_t_1()
            .border_color(p.line)
            .bg(if self.dark {
                rgb(0x262627)
            } else {
                rgb(0xfaf9f7)
            });
        let info = |title: String, subtitle: String| {
            col()
                .flex_1()
                .gap(px(1.))
                .child(label(title).font_weight(STRONG))
                .child(caption(subtitle, p))
        };
        let preview = |index| {
            control(Icon::Eye, p)
                .action("preview", cx, Action::Preview(active, index))
                .tooltip(hint("Preview    Space", p))
        };
        if from {
            let (title, description) = if let Some(e) = item {
                (e.name.clone(), description(e))
            } else {
                (
                    format!("{count} items selected"),
                    format!("{} in files", format::bytes(source.selected_bytes())),
                )
            };
            line = line
                .child(object(icon).size(px(31.)))
                .child(info(title, description));
            if let Some(index) = source.focus.filter(|i| source.selected.contains(i))
                && item.is_some_and(|e| e.kind == Kind::File)
            {
                line = line.child(preview(index));
            }
            if !self.connected() {
                line = line.child(primary("Choose server", p).h(px(30.)).action(
                    "destination",
                    cx,
                    Action::ChooseHost,
                ));
            }
            return Some(
                line.child(
                    control(Icon::Close, p)
                        .action("clear-selection", cx, Action::Deselect(active))
                        .tooltip(hint("Clear selection", p)),
                ),
            );
        }
        let path = paths::shorten(&target.path.label(), &target.home.label());
        let target_name = if upload {
            paths::host_label(&self.app.book, &self.app.target)
        } else {
            "This computer".into()
        };
        let existing = item.and_then(|e| {
            let matched = self.destination.lookup(&target.entries, &e.name)?;
            Some((matched, counterpart::match_note(e, matched)?))
        });
        let glyph = glyph(
            if upload {
                Icon::ArrowRight
            } else {
                Icon::ArrowLeft
            },
            p.ink_2,
        );
        let destination = format!("{target_name}   {path}");
        let mut details = if let Some((e, note)) = existing {
            let title = match note {
                "Older here" => "Older copy here",
                "Newer here" => "Newer copy here",
                _ => "Name already in use",
            };
            let sub = if single {
                destination.clone()
            } else {
                description(e)
            };
            let title = if e.kind == Kind::Folder && item.is_some_and(|v| v.kind == Kind::Folder) {
                "Existing folder"
            } else {
                title
            };
            let text = info(title.into(), sub)
                .tap("find-existing", cx, move |d| d.find_counterpart(active))
                .tooltip(hint("Show the existing item", p));
            let mut line = row().flex_1().child(text);
            if e.kind == Kind::File && item.is_some_and(|v| v.kind == Kind::File) {
                let both = if self.layout.pane(side) > 415. {
                    button("View both", p).bg(p.pill)
                } else {
                    control(Icon::Eye, p)
                };
                line = line.child(
                    both.tap("view-both", cx, Self::view_both)
                        .tooltip(hint("View both copies    Shift Space", p)),
                );
            }
            line
        } else {
            let title = item.map_or_else(|| format!("{count} items"), |e| e.name.clone());
            row().flex_1().child(info(title, destination.clone()))
        };
        details = details.overflow_hidden();
        let mut send = primary(if upload { "Upload" } else { "Download" }, p)
            .h(px(32.))
            .gap(px(6.))
            .px(px(12.));
        if self.layout.pane(side) > 470. {
            send = send.child(
                detail(
                    if cfg!(target_os = "macos") {
                        "⌘ ↵"
                    } else {
                        "Ctrl ↵"
                    },
                    p.surface,
                )
                .opacity(0.7),
            );
        }
        let end = if target.loading {
            button("Loading…", p).text_color(p.ink_3).into_any_element()
        } else {
            send.action("send", cx, Action::Send(active))
                .tooltip(hint(format!("Copy to {destination}"), p))
                .into_any_element()
        };
        if !upload && !single {
            line = line.child(end).child(details).child(glyph);
        } else {
            line = line.child(glyph).child(details).child(end);
        }
        Some(line)
    }
}

#[cfg(test)]
mod tests {
    use super::{Arc, Destination, Entry, Kind};
    #[test]
    fn refresh_and_selection_both_invalidate_the_destination() {
        let make = |size| {
            Arc::new(vec![Entry {
                name: "Film".into(),
                kind: Kind::File,
                size,
                modified: None,
                hidden: false,
                target: None,
            }])
        };
        let mut hint = Destination::default();
        let first = make(9);
        assert!(hint.lookup(&first, "film").is_none());
        assert_eq!(hint.lookup(&first, "Film").unwrap().size, 9);
        assert_eq!(hint.lookup(&make(13), "Film").unwrap().size, 13);
    }
}
