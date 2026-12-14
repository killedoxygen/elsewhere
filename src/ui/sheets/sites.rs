//! Sites are places kept by name. A site record never holds a password.
use super::*;
use engine::book::sites::{Import, Site};

impl Desktop {
    pub(super) fn sites(&self, preview: Option<&Import>, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let sites = preview.map_or(&self.app.book.sites, |p| &p.sites);
        let (say, qualify) = match preview {
            Some(preview) => (
                format!(
                    "Bring {}?",
                    kit::format::count(preview.sites.len(), "site", "sites")
                ),
                format!(
                    "Only names and addresses come across. {} left out, and the sites you have stay.",
                    match preview.skipped {
                        1 => "1 was".to_owned(),
                        n => format!("{n} were"),
                    }
                ),
            ),
            None if sites.is_empty() => (
                "No sites yet.".to_owned(),
                "Keep a host from its tab, add an address here, or bring sites from FileZilla or Cyberduck.".to_owned(),
            ),
            None => ("Sites".to_owned(), "Places kept by name.".to_owned()),
        };
        let mut rows = col();
        for site in sites {
            let id = site.id;
            let address = site.address.clone();
            let mut item = kit::line(p)
                .raised()
                .glyph(Icon::Host, p.ink_2)
                .name(site.name.clone())
                .strong(true)
                .note(Some(address.clone().into()));
            if preview.is_none() {
                let live = site.production;
                let open = site.address.clone();
                item = item
                    .trail(
                        row()
                            .gap(px(6.))
                            .flex_none()
                            .child(tick(live, false, p))
                            .child(detail("Live", p.ink_2))
                            .tap(("live", id), cx, move |d: &mut Self| {
                                if let Some(site) = d.app.book.sites.iter_mut().find(|s| s.id == id)
                                {
                                    site.production = !site.production;
                                    d.app.save_book();
                                }
                            })
                            .tooltip(hint(
                                "A live site says so before anything on it is deleted or replaced",
                                p,
                            )),
                    )
                    .trail(
                        row()
                            .flex_none()
                            .gap(px(2.))
                            .child(control(Icon::Rename, p).size(px(24.)).tap(
                                ("edit-site", id),
                                cx,
                                move |d: &mut Self| {
                                    d.ask(Dialog::SiteAddress(Some(id)), address.clone())
                                },
                            ))
                            .child(control(Icon::Trash, p).size(px(24.)).tap(
                                ("forget-site", id),
                                cx,
                                move |d: &mut Self| d.ask(Dialog::ForgetSite(id), ""),
                            )),
                    )
                    .trail(kit::answer("Open", false, false, p).bg(p.pill).tap(
                        ("open-site", id),
                        cx,
                        move |d: &mut Self| {
                            d.dismiss();
                            match engine::address::Request::parse(&open) {
                                Ok(request) => {
                                    let side = d
                                        .app
                                        .folders
                                        .panes()
                                        .into_iter()
                                        .find(|&s| !d.app.folders.front(s).is_here())
                                        .unwrap_or(d.shown());
                                    d.apply(Action::OpenIn(side, request))
                                }
                                Err(e) => d.app.notice(e.to_string()),
                            }
                        },
                    ));
            } else {
                item = item.still();
            }
            let item = item.into_row();
            rows = rows.child(item);
        }
        let mut body = col().gap(px(12.)).child(self.sentence(say, qualify));
        if !sites.is_empty() {
            body = body.child(
                div()
                    .mx(px(-4.))
                    .max_h(px((self.layout.height - 224.).min(390.)))
                    .id("sites")
                    .overflow_y_scroll()
                    .child(rows),
            );
        }
        if preview.is_some() {
            return body.child(self.footer("Cancel", "Bring them", false, cx));
        }
        let pick = kit::secondary("Bring from a file…", p)
            .id("import-sites")
            .cursor_pointer()
            .on_click(cx.listener(|_, _, _, cx| {
                let selection = cx.prompt_for_paths(PathPromptOptions {
                    files: true,
                    directories: false,
                    multiple: false,
                    prompt: Some("Read sites from".into()),
                });
                cx.spawn(async move |this, cx| {
                    let Ok(Ok(Some(files))) = selection.await else {
                        return;
                    };
                    let Some(path) = files.into_iter().next() else {
                        return;
                    };
                    let preview = cx
                        .background_executor()
                        .spawn(async move { Import::read(&path) })
                        .await;
                    let _ = this.update(cx, |this, cx| {
                        if !matches!(this.view.dialog, Some(Dialog::Sites)) {
                            return;
                        }
                        match preview {
                            Ok(list) => this.ask(Dialog::ImportSites(list), ""),
                            Err(e) => this.app.notice(e.to_string()),
                        }
                        cx.notify()
                    });
                })
                .detach()
            }));
        body.child(
            row()
                .gap(px(6.))
                .justify_end()
                .child(pick)
                .child(
                    primary("Add a site", p).tap("add-site", cx, |d: &mut Self| {
                        d.ask(Dialog::SiteAddress(None), "")
                    }),
                ),
        )
    }

    pub(super) fn edit_site(&mut self, dialog: Dialog, value: String) {
        match dialog {
            Dialog::SiteAddress(id) => {
                let address = match engine::address::Request::parse(value.trim()) {
                    Ok(request) => request.address(),
                    Err(e) => return self.app.notice(e.to_string()),
                };
                let name = self
                    .app
                    .book
                    .sites
                    .iter()
                    .find(|s| Some(s.id) == id)
                    .map_or_else(|| address.clone(), |s| s.name.clone());
                return self.ask(Dialog::SiteName(id, address), name);
            }
            Dialog::SiteName(id, address) => {
                let mut site = match Site::new(&value, &address) {
                    Ok(site) => site,
                    Err(e) => return self.app.notice(e.to_string()),
                };
                if self.app.book.sites.iter().any(|s| {
                    Some(s.id) != id
                        && (s.address == site.address || s.name.eq_ignore_ascii_case(&site.name))
                }) {
                    return self
                        .app
                        .notice("A site with that name or address is already kept.");
                }
                if let Some(id) = id {
                    site.id = id;
                    site.production = self
                        .app
                        .book
                        .sites
                        .iter()
                        .any(|s| s.id == id && s.production);
                }
                self.app.book.sites.retain(|s| s.id != site.id);
                self.app.book.sites.insert(0, site);
            }
            Dialog::ForgetSite(id) => self.app.book.sites.retain(|s| s.id != id),
            Dialog::ImportSites(list) => {
                for site in list.sites {
                    if !self.app.book.sites.iter().any(|s| {
                        s.address == site.address || s.name.eq_ignore_ascii_case(&site.name)
                    }) {
                        self.app.book.sites.push(site);
                    }
                }
            }
            _ => return,
        }
        self.app.save_book();
        self.ask(Dialog::Sites, "");
    }
}
