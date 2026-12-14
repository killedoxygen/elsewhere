//! What is asked over everything else. A prompt says the thing, then qualifies it in a
//! quieter tone, and its button repeats the verb.
mod info;
mod keys;
mod preview;
mod review;
mod settings;
mod sites;
mod transfer;

pub(super) use info::Info;

use super::*;
use crate::model::{BatchEdit, Selection};
use engine::{compare::Scope, transfer::Policy};
use explorer::Kind;
use kit::field;
use std::sync::Arc;

/// "3 files", "a folder", "2 folders and 5 files".
fn counted(kinds: &[Kind]) -> String {
    let folders = kinds.iter().filter(|kind| **kind == Kind::Folder).count();
    let files = kinds.len() - folders;
    let some = |n: usize, one: &str, many: &str| match n {
        1 => format!("1 {one}"),
        n => format!("{n} {many}"),
    };
    match (folders, files) {
        (0, n) => some(n, "file", "files"),
        (n, 0) => some(n, "folder", "folders"),
        (f, n) => format!(
            "{} and {}",
            some(f, "folder", "folders"),
            some(n, "file", "files")
        ),
    }
}

impl Desktop {
    pub(in crate::ui) fn modal(&self, sheet: Div) -> Div {
        div()
            .absolute()
            .inset_0()
            .flex()
            .justify_center()
            .items_center()
            .occlude()
            .child(Reveal::Sheet.show("modal-sheet", sheet))
    }

    pub(super) fn sheet(&self, dialog: Dialog, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let (width, body): (f32, Div) = match dialog {
            Dialog::Sites => (486., self.sites(None, cx)),
            Dialog::ImportSites(list) => (486., self.sites(Some(&list), cx)),
            Dialog::Server(form) => (
                466.,
                col()
                    .gap(px(12.))
                    .child(self.sentence(
                        form.title(),
                        "Field by field, for when you have the details and not an address.",
                    ))
                    .child(form.view(p, cx)),
            ),
            Dialog::Settings => (
                318.,
                col()
                    .child(
                        label("Settings")
                            .font_weight(STRONG)
                            .text_size(px(14.))
                            .px(px(4.))
                            .pb(px(4.)),
                    )
                    .child(
                        self.settings(cx)
                            .list
                            .id("settings-scroll")
                            .track_scroll(&self.navigation.scroll)
                            .overflow_y_scroll()
                            .max_h(px((self.layout.height - 98.).max(60.)))
                            .mx(px(-9.)),
                    ),
            ),
            Dialog::Keys => (872., self.keys_sheet()),
            Dialog::Transfer(id) => (448., self.transfer_details(id, cx)),
            Dialog::Preview(side, node) => (760., self.preview(side, node, cx)),
            Dialog::Versions(files, shown) => (1080., self.versions(files, shown, cx)),
            Dialog::Info(items) => (322., self.info(&items, cx)),
            Dialog::Edits => (480., self.edits(cx)),
            Dialog::Review { source, both } => (458., self.review(source, both, cx)),
            other => (372., self.prompt(other, cx)),
        };
        let sheet = surface(p)
            .w(px(width.min(self.layout.width - 32.)))
            .max_h(px(self.layout.height - 36.))
            .p(px(16.))
            .on_mouse_down_out(cx.listener(|d, _, _, cx| {
                if d.menu.is_none() {
                    d.dismiss();
                }
                cx.notify();
            }))
            .child(body);
        self.modal(sheet)
    }

    /// The buttons under a prompt: the way out, then the verb.
    pub(super) fn footer(
        &self,
        cancel: &'static str,
        action: impl Into<SharedString>,
        danger: bool,
        cx: &Context<Self>,
    ) -> Div {
        let p = self.palette;
        row()
            .flex_none()
            .pt(px(6.))
            .justify_end()
            .gap(px(6.))
            .child(
                button(cancel, p)
                    .bg(p.pill)
                    .font_weight(STRONG)
                    .tap("back", cx, Self::dismiss),
            )
            .child(
                primary(action, p)
                    .when(danger, |s| s.bg(p.danger).text_color(p.on_danger))
                    .tap("submit", cx, Self::submit),
            )
    }

    /// One labelled field of a sheet that has two.
    fn labelled(&self, title: &'static str, which: Field, value: &str, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let second = which == Field::Second;
        let typing = self.editing == Some(which);
        row()
            .gap(px(8.))
            .child(label(title).w(px(64.)).flex_none().text_color(p.ink_2))
            .child(
                field(p)
                    .flex_1()
                    .h(px(30.))
                    .bg(p.surface)
                    .border_color(if typing { p.accent } else { p.line_strong })
                    .child(self.editor(which, value, if second { "" } else { "launch-" }))
                    .tap(title, cx, move |d: &mut Self| {
                        d.view.on_second = second;
                        d.view.focus_prompt = Focus::Take;
                    }),
            )
    }

    fn prompt(&self, dialog: Dialog, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let app = &self.app;
        let mut body = col().gap(px(12.));
        let confirm = matches!(
            dialog,
            Dialog::Quit | Dialog::Delete(..) | Dialog::ForgetSite(_) | Dialog::Leave(_)
        );
        let mut danger = false;
        let mut after = None;
        let submit: SharedString = match &dialog {
            Dialog::Find(side) => {
                let name = app.pane(*side).path.leaf();
                body = body.child(self.sentence(
                    format!("Look below {name}"),
                    "for names that match. A star stands for anything and a question mark for one character.",
                ));
                "Look".into()
            }
            Dialog::Rename(items) => {
                let count = items.names.len();
                body = body
                    .child(
                        self.sentence(format!("Rename {count} items"), "Change part of each name."),
                    )
                    .child(self.labelled("Find", Field::Prompt, &self.view.prompt, cx))
                    .child(self.labelled("Replace", Field::Second, &self.view.second, cx));
                let renamed = items.renamed(&self.view.prompt, &self.view.second);
                if !renamed.is_empty() {
                    let mut names = col().gap(px(1.));
                    for (old, new) in renamed.iter().take(6) {
                        names = names.child(
                            row()
                                .gap(px(10.))
                                .child(detail(old.clone(), p.ink_3).flex_1())
                                .child(label(new.clone()).flex_1().text_size(px(12.))),
                        );
                    }
                    if renamed.len() > 6 {
                        names =
                            names.child(detail(format!("and {} more", renamed.len() - 6), p.ink_3));
                    }
                    after = Some(names);
                }
                format!("Rename {}", renamed.len().max(1)).into()
            }
            Dialog::SiteAddress(_) => {
                body = body.child(self.sentence(
                    "Where is the site?",
                    "An address such as sam@studio or a URL. Passwords are kept in the keychain, never here.",
                ));
                "Next".into()
            }
            Dialog::SiteName(_, address) => {
                body = body.child(self.sentence("Name this site.", address.clone()));
                "Keep".into()
            }
            Dialog::ForgetSite(id) => {
                let name = app
                    .book
                    .sites
                    .iter()
                    .find(|s| s.id == *id)
                    .map_or("this site", |s| s.name.as_str());
                body = body.child(self.sentence(
                    format!("Forget {name}?"),
                    "Its files and anything kept in the keychain stay as they are.",
                ));
                "Forget".into()
            }
            Dialog::FileLimit => {
                body = body.child(self.sentence(
                    "How many files at once?",
                    "Shared across transfers in this window. Enter 0 to choose automatically.",
                ));
                "Set".into()
            }
            Dialog::Bandwidth => {
                body = body.child(self.sentence(
                    "How fast may files cross?",
                    "In KiB a second, shared by everything this window sends. 0 is as fast as it goes.",
                ));
                "Set".into()
            }
            Dialog::Delete(items) => {
                danger = true;
                let what = counted(&items.kinds);
                let (from, qualify) = match items.root.host() {
                    Some(host) => (
                        format!(" from {}", words::paths::host_label(&app.book, host)),
                        "It is removed from the server at once. This can’t be undone.",
                    ),
                    None => (
                        String::new(),
                        "It is removed at once, not moved to the Trash. This can’t be undone.",
                    ),
                };
                let name = match items.names.as_slice() {
                    [one] => format!("“{one}”"),
                    _ => what.clone(),
                };
                if let Some(site) = items.root.host().and_then(|h| app.book.production_site(h)) {
                    body = body.child(
                        label(format!("{} is live", site.name))
                            .text_color(p.danger)
                            .font_weight(STRONG),
                    );
                }
                body = body.child(self.sentence(format!("Delete {name}{from}?"), qualify));
                match items.names.len() {
                    1 => "Delete".into(),
                    n => format!("Delete {n}").into(),
                }
            }
            Dialog::Leave(host) => {
                let name = words::paths::host_label(&app.book, host);
                let crossing = app.crossing(host);
                let running = app
                    .jobs
                    .running()
                    .map(|i| &app.jobs[i])
                    .find(|job| job.task.hosts().any(|h| h == host));
                let qualify = match running {
                    Some(job) => format!(
                        "{} is at {}. It will carry on from there next time.",
                        job.task.to.name(),
                        words::jobs::pace(job).amount
                    ),
                    None => "They will carry on from where they are next time.".into(),
                };
                body = body.child(self.sentence(
                    format!(
                        "Close {name} while {} crossing?",
                        match crossing {
                            1 => "1 file is".to_owned(),
                            n => format!("{n} files are"),
                        }
                    ),
                    qualify,
                ));
                "Close".into()
            }
            Dialog::Quit => {
                let qualify = match (app.busy(), app.edits.is_empty()) {
                    (true, _) if app.book.private => {
                        "Nothing is remembered between runs, so what is crossing will be stopped."
                    }
                    (true, _) => "What is crossing will carry on from where it is next time.",
                    (false, false) => {
                        "Files open in your editor stop being sent back. Your copies of them stay on this computer."
                    }
                    _ => "",
                };
                body = body.child(self.sentence("Close Elsewhere?", qualify));
                "Close".into()
            }
            Dialog::Editor => {
                body = body.child(self.sentence(
                    "Which editor opens files?",
                    "A program’s path or a command. Empty means the one this computer already uses.",
                ));
                "Set".into()
            }
            Dialog::Pin => {
                let qualify = match app.pair() {
                    Some(pair) => {
                        let (local, remote) = words::paths::of_pair(app, &pair);
                        format!(
                            "{} and {} on {} open together from the shelf.",
                            local.path,
                            remote.path,
                            words::paths::host_label(&app.book, &pair.host)
                        )
                    }
                    None => String::new(),
                };
                body = body.child(self.sentence("Save as a pair.", qualify));
                "Save".into()
            }
            _ => unreachable!("specialized sheet"),
        };
        if !confirm && !matches!(dialog, Dialog::Rename(_)) {
            body = body.child(
                field(p)
                    .bg(p.surface)
                    .border_color(p.accent)
                    .child(self.input.clone()),
            );
        }
        if let Some(after) = after {
            body = body.child(after);
        }
        let cancel = if matches!(dialog, Dialog::Leave(_)) {
            "Keep it open"
        } else {
            "Cancel"
        };
        body.child(self.footer(cancel, submit, danger, cx))
    }

    pub(super) fn submit(&mut self) {
        let Some(dialog) = self.view.dialog.clone() else {
            return;
        };
        let value = self.view.prompt.clone();
        let action = match dialog {
            Dialog::Find(side) => {
                if value.trim().is_empty() {
                    return self.app.notice("Say what to look for.");
                }
                return self.look_below(side, value.trim());
            }
            Dialog::Rename(items) => {
                let (find, with) = (value, self.view.second.clone());
                if items.renamed(&find, &with).is_empty() {
                    return self.app.notice("None of the names contain that.");
                }
                if items
                    .renamed(&find, &with)
                    .iter()
                    .any(|(_, new)| items.root.descend(new).is_err())
                {
                    return self
                        .app
                        .notice("One of the new names is not a name a file can have.");
                }
                self.app.edit_many(items, BatchEdit::Rename { find, with });
                return self.dismiss();
            }
            Dialog::SiteAddress(_)
            | Dialog::SiteName(..)
            | Dialog::ForgetSite(_)
            | Dialog::ImportSites(_) => return self.edit_site(dialog, value),
            Dialog::FileLimit => {
                let max = engine::transfer::MAX_PENDING_FILES;
                let Ok(n) = value.trim().parse::<usize>() else {
                    return self.app.notice("Enter a whole number.");
                };
                if n > max {
                    return self.app.notice(format!("Enter a number from 0 to {max}."));
                }
                self.app.limit_files(n);
                return self.dismiss();
            }
            Dialog::Bandwidth => {
                let Ok(kib) = value.trim().parse::<u64>() else {
                    return self.app.notice("A whole number, or 0 for no limit.");
                };
                self.app.limit(kib);
                return self.dismiss();
            }
            Dialog::Info(items) => {
                if let Some(mode) = self.info.as_ref().and_then(Info::changed) {
                    if let Some(review) = self.info.as_mut().and_then(|i| i.review.as_ref()) {
                        if !matches!(review.plan.get(),Some(Ok(plan)) if plan.changes(mode)>0) {
                            return;
                        }
                        let review = self.info.take().unwrap().review.unwrap();
                        self.app.change_permissions(&items, review, mode);
                    } else {
                        self.app.edit_many(items, BatchEdit::Permissions(mode));
                    }
                }
                return self.dismiss();
            }
            Dialog::Editor => Action::SetEditor(value),
            Dialog::Pin => Action::Pin(value),
            Dialog::Delete(items) => {
                self.app.remove(&items, false);
                return self.dismiss();
            }
            Dialog::Leave(host) => {
                self.dismiss();
                self.close_fields();
                return self.app.disconnect(&host);
            }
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
        self.apply(action);
    }

    /// Keys while a sheet is open. True when the key was the sheet's.
    pub(super) fn sheet_key(
        &mut self,
        dialog: Dialog,
        key: &str,
        m: Modifiers,
        held: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        match (key, dialog) {
            ("tab" | "escape" | "enter", Dialog::Server(form)) if !held => {
                form.key(key, m.shift, w, cx, self)
            }
            ("escape", _) | ("space", Dialog::Preview(..) | Dialog::Versions(..)) => self.dismiss(),
            (
                "up" | "down" | "left" | "right" | "space" | "tab" | "home" | "end",
                Dialog::Info(items),
            ) => self.permission_key(&items, key, m.shift, held),
            ("tab", Dialog::Rename(_)) if !held => {
                self.view.on_second = !self.view.on_second;
                self.view.focus_prompt = Focus::TakeAndSelect;
            }
            ("tab" | "left" | "right", Dialog::Versions(files, side)) => {
                let next = match key {
                    "left" => Side::Left,
                    "right" => Side::Right,
                    _ => side.opposite(),
                };
                self.view.dialog = Some(Dialog::Versions(files, next));
            }
            (
                "up" | "down" | "pageup" | "pagedown" | "home" | "end",
                Dialog::Preview(side, ..) | Dialog::Versions(_, side),
            ) => self.scroll_preview(side, key),
            (_, Dialog::Versions(..)) => return false,
            ("left" | "right", Dialog::Preview(side, _)) => {
                let pane = self.app.pane(side);
                let step = if key == "left" { -1 } else { 1 };
                let next = std::iter::successors(pane.focus, |i| i.checked_add_signed(step))
                    .skip(1)
                    .take_while(|&i| i < pane.rows())
                    .find(|&i| pane.at(i).kind == Kind::File);
                if let Some(next) = next {
                    self.apply(Action::Preview(side, next))
                }
            }
            ("e", Dialog::Preview(side, file))
                if m.secondary(cx)
                    && !held
                    && matches!(
                        self.app.preview[side as usize],
                        crate::model::Preview::Text(..)
                    ) =>
            {
                self.dismiss();
                self.apply(Action::EditFile(file))
            }
            // Nothing that removes or closes goes ahead on a key held down from before.
            (
                "enter",
                Dialog::Delete(..) | Dialog::ForgetSite(_) | Dialog::Quit | Dialog::Leave(_),
            ) if held => {}
            ("enter", _) if !held => self.submit(),
            _ => return false,
        }
        true
    }
}
