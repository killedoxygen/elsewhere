//! Everything about a file, and who may do what with it. Permissions are tick boxes with
//! the number beside them.
use super::*;
use kit::{format, object};

/// What the sheet shows about the items it was opened on.
pub(in crate::ui) struct Info {
    pub name: String,
    pub facts: String,
    pub icon: Icon,
    pub place: String,
    pub modified: String,
    pub leads: Option<String>,
    details: explorer::Details,
    folders: bool,
    pub review: Option<crate::model::Review>,
    /// The permission bits as they were, when every item agrees on them.
    original: Option<u32>,
    /// The bits as ticked now.
    bits: u32,
    /// Permissions are known for some item and can be set here.
    pub changeable: bool,
}

impl Info {
    /// The bits to set, when the ticks no longer say what the files have.
    pub fn changed(&self) -> Option<u32> {
        (self.changeable && (self.original != Some(self.bits) || self.review.is_some()))
            .then_some(self.bits)
    }
}

impl Desktop {
    /// Open the sheet about a selection, reading what the folder already lists of it.
    pub(in crate::ui) fn open_info(&mut self, items: Arc<Selection>) {
        let app = &self.app;
        let Some(tab) = app
            .folders
            .iter()
            .find(|tab| tab.node().as_ref() == Some(&items.root))
        else {
            return;
        };
        // The names are paths under the folder: in a tree an item can be rows deep.
        let wanted: std::collections::HashSet<&str> =
            items.names.iter().map(String::as_str).collect();
        let pane = &tab.folder;
        let entries: Vec<&explorer::Entry> = (0..pane.rows())
            .filter(|&row| wanted.contains(pane.relative(row).as_ref()))
            .map(|row| pane.at(row))
            .collect();
        let Some(first) = entries.first() else { return };
        let bytes: u64 = entries
            .iter()
            .filter(|entry| entry.kind == Kind::File)
            .map(|entry| entry.size)
            .sum();
        let (name, facts) = match entries.as_slice() {
            [one] if one.kind == Kind::File => (
                one.name.clone(),
                format!("{}, {}", one.kind_label(), format::bytes(one.size)),
            ),
            [one] => (one.name.clone(), one.kind_label()),
            many => {
                let kinds: Vec<Kind> = many.iter().map(|entry| entry.kind).collect();
                (
                    counted(&kinds),
                    if bytes > 0 {
                        format::bytes(bytes)
                    } else {
                        String::new()
                    },
                )
            }
        };
        let modes: Vec<u32> = entries.iter().filter_map(|e| e.permissions).collect();
        let agreed = modes
            .first()
            .copied()
            .filter(|first| modes.len() == entries.len() && modes.iter().all(|m| m == first));
        let storage = items.root.storage(&app.pool).is_some();
        let here = items.root.host().is_none();
        let info = Info {
            name,
            facts,
            icon: explorer::view::object_for(&first.name, first.kind, here),
            place: words::paths::sentence(app, &items.listed_in()),
            modified: if entries.len() == 1 {
                format::date(first.modified)
            } else {
                String::new()
            },
            leads: first.target.clone().filter(|_| entries.len() == 1),
            details: if entries.len() == 1 {
                first.details
            } else {
                Default::default()
            },
            folders: entries.iter().any(|e| e.kind == Kind::Folder),
            review: None,
            original: agreed,
            bits: agreed.or(modes.first().copied()).unwrap_or(0o644),
            changeable: !modes.is_empty()
                && !storage
                && (cfg!(unix) || !here)
                && entries
                    .iter()
                    .all(|e| matches!(e.kind, Kind::File | Kind::Folder)),
        };
        self.ask(Dialog::Info(items), "");
        self.info = Some(info);
    }

    pub(super) fn info(&self, items: &Arc<Selection>, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let Some(info) = &self.info else {
            return div();
        };
        let fact = |title: &'static str, value: String| {
            row()
                .min_h(px(24.))
                .gap(px(10.))
                .items_start()
                .child(detail(title, p.ink_3).w(px(74.)).flex_none().pt(px(2.)))
                .child(div().flex_1().min_w_0().child(value))
        };
        let mut body = col()
            .id("file-facts")
            .max_h(px((self.layout.height - 70.).max(60.)))
            .overflow_y_scroll()
            .gap(px(12.))
            .child(
                row()
                    .gap(px(12.))
                    .child(object(info.icon).size(px(40.)))
                    .child(
                        col()
                            .flex_1()
                            .min_w_0()
                            .child(div().font_weight(STRONG).child(info.name.clone()))
                            .child(detail(info.facts.clone(), p.ink_3)),
                    ),
            );
        let mut facts = col().child(fact("Where", info.place.clone()));
        if !info.modified.is_empty() {
            facts = facts.child(fact("Modified", info.modified.clone()));
        }
        if let Some(created) = info.details.created {
            facts = facts.child(fact("Created", format::date(Some(created))));
        }
        if let Some(owner) = info.details.owner {
            facts = facts.child(fact("Owner ID", owner.to_string()));
        }
        if let Some(group) = info.details.group {
            facts = facts.child(fact("Group ID", group.to_string()));
        }
        if let Some(leads) = &info.leads {
            facts = facts.child(fact("Leads to", leads.clone()));
        }
        if info.details.target_exists == Some(false) {
            facts = facts.child(fact("Link", "Target missing".into()));
        }
        if info.details.readable == Some(false) {
            facts = facts.child(fact("Access", "No permission to list this folder".into()));
        }
        body = body.child(facts);
        if info.changeable {
            let bits = info.bits;
            let mut grid = col().gap(px(2.)).child(
                row().h(px(22.)).child(div().flex_1()).children(
                    ["Read", "Write", "Run"]
                        .map(|word| row().w(px(44.)).justify_center().child(caption(word, p))),
                ),
            );
            for (who, shift) in [("Owner", 6), ("Group", 3), ("Everyone", 0)] {
                let mut line = row().h(px(24.)).child(label(who).flex_1());
                for (n, bit) in [4u32, 2, 1].into_iter().enumerate() {
                    let mask = bit << shift;
                    let on = bits & mask != 0;
                    line = line.child(row().w(px(44.)).justify_center().child(
                        tick(on, false, p).tap(
                            ("bit", shift * 3 + n as u32),
                            cx,
                            move |d: &mut Self| {
                                if let Some(info) = &mut d.info {
                                    info.bits ^= mask;
                                }
                            },
                        ),
                    ));
                }
                grid = grid.child(line);
            }
            body = body
                .child(
                    row()
                        .gap(px(8.))
                        .child(detail("Who can do what", p.ink_3))
                        .child(detail(format!("{bits:03o}"), p.ink_2)),
                )
                .child(grid);
            if info.folders {
                let items = items.clone();
                body = body.child(
                    row()
                        .gap(px(8.))
                        .child(tick(info.review.is_some(), false, p))
                        .child(label("Include everything inside"))
                        .tap("inside", cx, move |d: &mut Self| {
                            if let Some(info) = d.info.as_mut() {
                                info.review = if info.review.is_some() {
                                    None
                                } else {
                                    Some(d.app.review_permissions(&items))
                                };
                            }
                        }),
                );
            }
            if let Some(review) = &info.review {
                let text = match review.plan.get() {
                    None => "Counting files and folders…".to_string(),
                    Some(Err(error)) => format!("Couldn’t count the selection. {error:#}"),
                    Some(Ok(plan)) => {
                        let mut text = match plan.changes(bits) {
                            0 => format!(
                                "All {} items already have these permissions.",
                                plan.count()
                            ),
                            count => format!(
                                "Change {count} of {} items to {bits:03o}. Hidden files are included.",
                                plan.count()
                            ),
                        };
                        if plan.skipped > 0 {
                            text.push_str(&format!(
                                " Skipping {} links or special files.",
                                plan.skipped
                            ));
                        }
                        text
                    }
                };
                body = body.child(div().text_color(p.ink_2).child(text));
            }
        }
        let changed = info.changed().is_some();
        let ready = info.review.as_ref().is_none_or(
            |review| matches!(review.plan.get(),Some(Ok(plan)) if plan.changes(info.bits)>0),
        );
        div().child(
            body.child(
                row()
                    .justify_end()
                    .gap(px(6.))
                    .pt(px(4.))
                    .when(changed, |r| {
                        r.child(button("Cancel", p).bg(p.pill).font_weight(STRONG).tap(
                            "cancel-info",
                            cx,
                            Self::dismiss,
                        ))
                    })
                    .when(ready, |r| {
                        r.child(primary(if changed { "Change" } else { "Done" }, p).tap(
                            "done-info",
                            cx,
                            Self::submit,
                        ))
                    }),
            ),
        )
    }
}
