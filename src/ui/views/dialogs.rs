use super::*;
use crate::{files::Edit, workspace::compare::Scope};

impl Desktop {
    pub(in crate::ui) fn dialog(&self, dialog: Dialog, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let switcher = matches!(dialog, Dialog::Connect);
        let (title, width, body) = match dialog {
            Dialog::Results(side) => ("Search results".into(), 502., self.search_results(side, cx)),
            Dialog::Sites => ("Saved sites".into(), 486., self.sites(None, cx)),
            Dialog::ImportSites(list) => ("Review sites".into(), 486., self.sites(Some(&list), cx)),
            Dialog::Server(form) => (form.title(), 466., form.view(p, cx)),
            Dialog::Connect => {
                let (width, height) = self.switcher_size();
                (
                    "Where to?".into(),
                    width,
                    self.server_choices(false, &self.candidates(), cx)
                        .flex_none()
                        .h(px(height)),
                )
            }
            Dialog::Settings => (
                "Settings".into(),
                304.,
                col().child(
                    div()
                        .id("settings-scroll")
                        .overflow_y_scroll()
                        .max_h(px(self.layout.height - 116.))
                        .child(self.settings(cx)),
                ),
            ),
            Dialog::Transfer(id) => self.transfer_details(id, cx),
            Dialog::Preview(side, _, node) => {
                (node.name().to_owned(), 760., self.preview(side, node, cx))
            }
            Dialog::Versions(entries, active) => (
                entries[0].name.clone(),
                1080.,
                self.versions(&entries, active, cx),
            ),
            Dialog::Edits => ("Open edits".into(), 480., self.edits(cx)),
            Dialog::Review { source, both } => {
                ("Review changes".into(), 458., self.review(source, both, cx))
            }
            other => self.prompt(other, cx),
        };
        let sheet = surface(p)
            .w(px(width.min(self.layout.width - 32.)))
            .max_h(px(self.layout.height - 36.))
            .p(px(16.))
            .gap(px(12.))
            .on_mouse_down_out(cx.listener(|d, _, _, cx| {
                if d.menu.is_none() {
                    d.dismiss();
                }
                cx.notify();
            }))
            .child(
                row()
                    .flex_none()
                    .child(
                        label(title)
                            .font_weight(STRONG)
                            .text_size(px(14.))
                            .line_height(px(22.))
                            .flex_1(),
                    )
                    .when(switcher, |r| r.child(self.enter_details(cx)).gap(px(6.)))
                    .child(control(Icon::Close, p).tap("close-sheet", cx, Self::dismiss)),
            )
            .child(body);
        div()
            .absolute()
            .inset_0()
            .flex()
            .justify_center()
            .items_center()
            .occlude()
            .bg(rgba(if self.dark { 0x00000066 } else { 0x25151738 }))
            .child(sheet)
    }

    fn prompt(&self, dialog: Dialog, cx: &Context<Self>) -> (String, f32, Div) {
        let p = self.palette;
        let mut body = col().gap(px(10.));
        let confirm = matches!(
            dialog,
            Dialog::Quit | Dialog::Delete(..) | Dialog::ForgetSite(_)
        );
        let (title, submit) = match dialog {
            Dialog::Find(side) => {
                body=body.child(detail(self.app.node(side).label(),p.ink_2))
                    .child("Search this folder and its subfolders. Use * for any text and ? for one character.");
                ("Find by name".into(), "Find")
            }
            Dialog::Permissions(items) => {
                body=body.child(detail(items.root.label(),p.ink_2))
                    .child(format!("Set permissions on {}. Enter three octal digits, such as 640. Subfolder contents stay unchanged.",items.description()));
                ("Permissions".into(), "Apply")
            }
            Dialog::Prefix(items) => {
                body = body
                    .child(detail(items.root.label(), p.ink_2))
                    .child(format!("Add the same prefix to {}.", items.description()));
                for name in items.names.iter().take(3) {
                    body = body.child(label(format!("{}{name}", self.app.view.prompt)));
                }
                ("Add prefix".into(), "Rename")
            }
            Dialog::SiteAddress(_) => {
                body=body.child("Enter user@host or a server URL. Sign-in details belong in your system keychain.");
                ("Site address".into(), "Next")
            }
            Dialog::SiteName(_, address) => {
                body = body.child(detail(address, p.ink_2));
                ("Name this site".into(), "Save")
            }
            Dialog::ForgetSite(id) => {
                let name = self
                    .app
                    .book
                    .sites
                    .iter()
                    .find(|s| s.id == id)
                    .map_or("this site", |s| s.name.as_str());
                body = body.child(format!(
                    "Remove {name} from saved sites? This leaves files and keychain entries alone."
                ));
                ("Remove site?".into(), "Remove")
            }
            Dialog::Bandwidth => {
                body=body.child("Set a shared limit in KiB/s for new transfers in this window. Enter 0 for unlimited.");
                ("Transfer speed".into(), "Save")
            }
            Dialog::GoTo(_) => ("Go to folder".into(), "Open"),
            Dialog::Rename(..) => ("Rename".into(), "Rename"),
            Dialog::NewFolder(_) => ("New folder".into(), "Create"),
            Dialog::Delete(side, name, _) => {
                if side == Side::Remote
                    && let Some(site) = self.app.book.production_site(&self.app.target)
                {
                    body = body.child(
                        label(format!("Production  /  {}", site.name))
                            .text_color(p.danger)
                            .font_weight(STRONG),
                    );
                }
                let place = if side == Side::Local {
                    "this computer"
                } else {
                    &self.app.target
                };
                body = body.child(div().child(format!(
                    "“{name}” will be removed from {place}. This can’t be undone."
                )));
                ("Delete this item?".into(), "Delete")
            }
            Dialog::Quit => {
                if self.app.busy() {
                    body = body.child(if self.app.book.private {
                        "Activity history is off. Unfinished transfers will be canceled."
                    } else {
                        "Transfers will pause. You can resume them from Transfers when you return."
                    });
                }
                if !self.app.edits.is_empty() {
                    body = body.child(
                        "Editor uploads will stop. Unsent copies stay in the local editing folder.",
                    );
                }
                ("Close Elsewhere?".into(), "Close")
            }
            Dialog::Editor => {
                body=body.child("Enter an application path or command. Leave it empty to use the default editor.");
                ("Text editor".into(), "Save")
            }
            Dialog::Pin => {
                if let Some(pair) = self.app.pair() {
                    let (local, remote) = paths::of_pair(&self.app, &pair);
                    body = body.child(self.place(local)).child(self.place(remote));
                }
                ("Save folder pair".into(), "Save")
            }
            _ => unreachable!("specialized dialog"),
        };
        if !confirm {
            body = body.child(field(p).child(self.input.clone()));
        }
        (
            title,
            372.,
            body.child(self.footer("Cancel", submit, confirm, cx)),
        )
    }
    pub(super) fn place(&self, place: paths::Place) -> Div {
        let p = self.palette;
        row()
            .gap(px(8.))
            .child(glyph(
                if place.host.is_some() {
                    Icon::Host
                } else {
                    Icon::Laptop
                },
                p.ink_3,
            ))
            .child(detail(
                place.host.unwrap_or_else(|| "This computer".into()),
                p.ink_2,
            ))
            .child(label(place.path).flex_1())
    }
    pub(super) fn footer(
        &self,
        cancel: &'static str,
        action: &'static str,
        danger: bool,
        cx: &Context<Self>,
    ) -> Div {
        let p = self.palette;
        row()
            .flex_none()
            .pt(px(6.))
            .justify_end()
            .gap(px(6.))
            .child(button(cancel, p).tap("back", cx, Self::dismiss))
            .child(
                primary(action, p)
                    .when(danger, |s| s.bg(p.danger).text_color(p.on_danger))
                    .tap("submit", cx, Self::submit),
            )
    }
    fn review(&self, source: Side, both: bool, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let table = &self.app.view.table;
        let mut body = col().gap(px(8.));
        let verb = |s| {
            if s == Side::Local {
                "Upload"
            } else {
                "Download"
            }
        };
        for s in [source, source.opposite()] {
            let t = table.totals(s);
            if t.count == 0 {
                continue;
            }
            let option = s != source;
            let line = row()
                .gap(px(8.))
                .h(px(26.))
                .when(option, |r| r.child(tick(both, false, p)))
                .child(
                    label(format!(
                        "{} {}",
                        verb(s),
                        format::count(t.count, "item", "items")
                    ))
                    .flex_1(),
                )
                .child(detail(format::bytes(t.bytes()), p.ink_2));
            body = if option {
                body.child(line.tap("include-other", cx, move |d| {
                    d.app.view.dialog = Some(Dialog::Review {
                        source,
                        both: !both,
                    })
                }))
            } else {
                body.child(line)
            };
        }
        let first = table.totals(source).replacements.len();
        let count = first
            + if both {
                table.totals(source.opposite()).replacements.len()
            } else {
                0
            };
        if count == 0 {
            body = body.child(detail("No files will be replaced or deleted.", p.ink_2));
        } else {
            let height = (count as f32 * 26.)
                .min(214.)
                .min(self.layout.height - 262.);
            body = body
                .child(div().text_color(p.ink_2).child(format!(
                    "{} will be replaced. Nothing will be deleted.",
                    format::count(count, "file", "files")
                )))
                .child(
                    uniform_list(
                        "replacements",
                        count,
                        cx.processor(move |this, range: std::ops::Range<usize>, _, _| {
                            let Comparison::Ready(plan) = &this.app.comparison else {
                                return Vec::new();
                            };
                            range
                                .map(|i| {
                                    let (s, k) = if i < first {
                                        (source, i)
                                    } else {
                                        (source.opposite(), i - first)
                                    };
                                    let index = this
                                        .app
                                        .view
                                        .table
                                        .totals(s)
                                        .replacements
                                        .get(k)
                                        .expect("replacement row");
                                    row()
                                        .gap(px(8.))
                                        .h(px(26.))
                                        .child(glyph(
                                            if s == Side::Local {
                                                Icon::ArrowRight
                                            } else {
                                                Icon::ArrowLeft
                                            },
                                            p.ink_2,
                                        ))
                                        .child(label(plan.rows[index].relative.clone()))
                                })
                                .collect()
                        }),
                    )
                    .h(px(height)),
                );
        }
        body.child(self.footer(
            "Back",
            if both { "Send both ways" } else { verb(source) },
            false,
            cx,
        ))
    }

    pub(super) fn submit(&mut self) {
        let Some(dialog) = self.app.view.dialog.clone() else {
            return;
        };
        let value = self.app.view.prompt.clone();
        if let Dialog::NewFolder(s) | Dialog::Rename(s, _) = &dialog
            && let Err(error) = self.app.pane(*s).path.validate_child(&value)
        {
            self.app.apply(Action::Notice(error.to_string()));
            return;
        }
        let action = match dialog {
            Dialog::Find(side) => {
                if value.is_empty() {
                    return self.app.notice("Enter a name or pattern.");
                }
                let Ok(pattern) = glob::Pattern::new(&value) else {
                    return self.app.notice("Check the search pattern.");
                };
                self.ask(Dialog::Results(side), "");
                return self.app.find(side, pattern);
            }
            Dialog::Permissions(items) => {
                let mode = match crate::transfer::permission_mode(&value) {
                    Ok(mode) => mode,
                    Err(e) => return self.app.notice(e.to_string()),
                };
                self.app
                    .edit_many(items, crate::app::BatchEdit::Permissions(mode));
                return self.dismiss();
            }
            Dialog::Prefix(items) => {
                if value.is_empty()
                    || items
                        .names
                        .iter()
                        .any(|n| items.root.child(&format!("{value}{n}")).is_err())
                {
                    return self.app.notice("Enter a valid filename prefix.");
                }
                self.app
                    .edit_many(items, crate::app::BatchEdit::Prefix(value));
                return self.dismiss();
            }
            Dialog::SiteAddress(_)
            | Dialog::SiteName(..)
            | Dialog::ForgetSite(_)
            | Dialog::ImportSites(_) => return self.edit_site(dialog, value),
            Dialog::Bandwidth => {
                let Ok(kib) = value.trim().parse::<u64>() else {
                    return self.app.notice("Enter a nonnegative whole number.");
                };
                self.app.limit(kib);
                return self.dismiss();
            }
            Dialog::Editor => Action::SetEditor(value),
            Dialog::Pin => Action::Pin(value),
            Dialog::GoTo(s) => {
                let pane = self.app.pane(s);
                Action::Navigate(s, pane.path.resolve(&value, &pane.home))
            }
            Dialog::NewFolder(s) => Action::Edit(s, Edit::NewFolder(value)),
            Dialog::Rename(s, old) => {
                if value == old {
                    return self.dismiss();
                }
                Action::Edit(s, Edit::Rename(old, value))
            }
            Dialog::Delete(s, name, kind) => Action::Edit(s, Edit::Delete(name, kind)),
            Dialog::Quit => Action::Quit,
            Dialog::Review { source, both } => Action::Sync(if both {
                Scope::Both
            } else {
                Scope::From(source)
            }),
            Dialog::Transfer(id) => {
                let Some((index, job)) = self
                    .app
                    .jobs
                    .find(id)
                    .filter(|(_, j)| matches!(j.status, Status::Conflict(_)))
                else {
                    return;
                };
                if value == job.task.to.name() || job.task.to.parent().child(&value).is_err() {
                    return;
                }
                Action::Resolve(index, Policy::Ask, Some(value))
            }
            _ => return,
        };
        self.dismiss();
        self.app.apply(action);
    }
}
