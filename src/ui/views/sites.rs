use super::*;
use crate::workspace::sites::{Import, Site};

impl Desktop {
    pub(super) fn sites(&self, preview: Option<&Import>, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let sites = preview.map_or(&self.app.book.sites, |p| &p.sites);
        let mut rows = col().gap(px(4.));
        if sites.is_empty() {
            rows=rows.child(div().text_color(p.ink_2).child("Save a server from its host menu, add an address here, or import FileZilla XML and Cyberduck bookmarks."));
        }
        for site in sites {
            let id = site.id;
            let name = site.name.clone();
            let address = site.address.clone();
            let mut item = row()
                .gap(px(6.))
                .h(px(48.))
                .flex_none()
                .child(glyph(Icon::Host, p.ink_2))
                .child(
                    col()
                        .flex_1()
                        .child(label(name.clone()).font_weight(STRONG))
                        .child(detail(address.clone(), p.ink_2)),
                );
            if preview.is_none() {
                let production = site.production;
                item = item
                    .child(
                        button(
                            if production {
                                "Production"
                            } else {
                                "Mark live"
                            },
                            p,
                        )
                        .when(production, |b| {
                            b.bg(p.selected).text_color(p.danger).font_weight(STRONG)
                        })
                        .tap(("production", id), cx, move |d| {
                            if let Some(site) = d.app.book.sites.iter_mut().find(|s| s.id == id) {
                                site.production = !site.production;
                                d.app.save_book();
                            }
                        }),
                    )
                    .child(
                        control(Icon::Rename, p).tap(("edit-site", id), cx, move |d| {
                            d.ask(Dialog::SiteAddress(Some(id)), address.clone())
                        }),
                    )
                    .child(
                        control(Icon::Trash, p).tap(("forget-site", id), cx, move |d| {
                            d.ask(Dialog::ForgetSite(id), "")
                        }),
                    );
                let address = site.address.clone();
                item = item.child(button("Open", p).bg(p.pill).tap(
                    ("open-site", id),
                    cx,
                    move |d| {
                        d.dismiss();
                        d.app.connect(address.clone())
                    },
                ));
            }
            rows = rows.child(item);
        }
        let mut body = col().gap(px(12.)).child(
            div()
                .max_h(px((self.layout.height - 224.).min(390.)))
                .id("sites")
                .overflow_y_scroll()
                .child(rows),
        );
        if let Some(preview) = preview {
            return body.child(div().text_color(p.ink_2).child(format!("{} skipped. Only names and server addresses will be imported. Existing sites will be kept.",preview.skipped)))
                .child(self.footer("Cancel","Import sites",false,cx));
        }
        let pick = button("Import…", p)
            .id("import-sites")
            .cursor_pointer()
            .on_click(cx.listener(|_, _, _, cx| {
                let selection = cx.prompt_for_paths(PathPromptOptions {
                    files: true,
                    directories: false,
                    multiple: false,
                    prompt: Some("Preview bookmarks".into()),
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
                        if !matches!(this.app.view.dialog, Some(Dialog::Sites)) {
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
        body = body.child(row().gap(px(8.)).justify_end().child(pick).child(
            primary("Add site", p).tap("add-site", cx, |d| d.ask(Dialog::SiteAddress(None), "")),
        ));
        body
    }

    pub(super) fn edit_site(&mut self, dialog: Dialog, value: String) {
        match dialog {
            Dialog::SiteAddress(id) => {
                let address = match crate::destination::Request::parse(value.trim()) {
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
                        .notice("This site name or address is already saved.");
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
