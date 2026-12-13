use super::*;

struct MenuList<'a, 'b> {
    list: Div,
    cx: &'a Context<'b, Desktop>,
    p: Palette,
    count: usize,
}
impl<'a, 'b> MenuList<'a, 'b> {
    fn new(cx: &'a Context<'b, Desktop>, p: Palette) -> Self {
        Self {
            list: col().p(px(5.)),
            cx,
            p,
            count: 0,
        }
    }
    fn push(&mut self, item: impl IntoElement) {
        self.list.extend([item.into_any_element()]);
    }
    fn gap(&mut self) {
        self.push(div().h(px(6.)).flex_none());
    }
    fn heading(&mut self, text: impl Into<SharedString>) {
        self.push(caption(text, self.p).px(px(8.)).py(px(5.)).flex_none());
    }
    fn item(&mut self, icon: Icon, name: impl Into<SharedString>, shortcut: &'static str) -> Div {
        let p = self.p;
        self.count += 1;
        let mut line = row()
            .h(px(28.))
            .flex_none()
            .rounded(px(7.))
            .px(px(6.))
            .gap(px(6.))
            .hover(move |s| s.bg(p.hover))
            .child(glyph(
                icon,
                if icon == Icon::Trash {
                    p.danger
                } else {
                    p.ink_2
                },
            ))
            .child(
                label(name)
                    .flex_1()
                    .when(icon == Icon::Trash, |s| s.text_color(p.danger)),
            );
        for key in shortcut.split_whitespace() {
            line = line.child(cap(
                if cfg!(target_os = "macos") && key == "Ctrl" {
                    "Cmd"
                } else {
                    key
                },
                p,
            ))
        }
        line
    }
    fn add(&mut self, line: Div, handler: impl Fn(&mut Desktop) + 'static) {
        self.push(line.tap(("command", self.count), self.cx, move |d| {
            d.menu = None;
            handler(d);
        }));
    }
    fn action(&mut self, icon: Icon, name: impl Into<SharedString>, keys: &'static str, a: Action) {
        let item = self.item(icon, name, keys);
        self.add(item, move |d| d.app.apply(a.clone()))
    }
    fn ask(
        &mut self,
        icon: Icon,
        name: &'static str,
        keys: &'static str,
        dialog: Dialog,
        prompt: String,
    ) {
        let item = self.item(icon, name, keys);
        self.add(item, move |d| d.ask(dialog.clone(), prompt.clone()))
    }
    fn copy(&mut self, name: &'static str, value: String) {
        let item = self.item(Icon::Copy, name, "");
        self.push(
            item.id(("path", self.count))
                .cursor_pointer()
                .on_click(self.cx.listener(move |d, _, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(value.clone()));
                    d.menu = None;
                    cx.notify()
                })),
        );
    }
    fn toggle(&mut self, name: &'static str, on: bool, f: impl Fn(&mut Desktop) + 'static) {
        let p = self.p;
        let line = row()
            .h(px(28.))
            .flex_none()
            .gap(px(10.))
            .px(px(10.))
            .rounded(px(7.))
            .hover(move |s| s.bg(p.hover))
            .child(tick(on, false, p))
            .child(label(name));
        self.push(line.tap(name, self.cx, f));
    }
}

impl Desktop {
    pub(in crate::ui) fn popup(&self, menu: Menu, pos: Point<Pixels>, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let app = &self.app;
        let mut m = MenuList::new(cx, p);
        let width = if matches!(menu, Menu::Protocols(_)) {
            174.
        } else if matches!(menu, Menu::Settings) {
            252.
        } else {
            270.
        };
        match menu {
            Menu::Settings => m.list = self.settings(cx),
            Menu::Batch => m.action(
                Icon::Close,
                "Cancel all transfers",
                "",
                Action::Batch(Batch::Cancel),
            ),
            Menu::Protocols(index) => {
                use connect::form::{ServerForm, Service};
                for (i, service) in Service::ALL.into_iter().enumerate() {
                    m.push(
                        row()
                            .h(px(30.))
                            .rounded(px(5.))
                            .px(px(10.))
                            .when(index == i, |s| s.bg(p.pill))
                            .hover(move |s| s.bg(p.hover))
                            .child(service.name())
                            .id(service.name())
                            .cursor_pointer()
                            .on_click(
                                cx.listener(move |d, _, w, cx| ServerForm::open(service, d, w, cx)),
                            ),
                    );
                }
            }
            Menu::Places => {
                let choose = m.item(Icon::Folder, "Choose folder…", "");
                m.push(
                    choose
                        .id("choose-local")
                        .cursor_pointer()
                        .on_click(cx.listener(|d, _, _, cx| {
                            d.browse_folder(cx);
                            cx.notify()
                        })),
                );
                m.ask(
                    Icon::GoTo,
                    "Go to folder…",
                    "Ctrl L",
                    Dialog::GoTo(Side::Local),
                    app.local.path.label(),
                );
                m.gap();
                for place in &app.view.places {
                    let location = place.location.clone();
                    let mut item = m.item(place.icon, place.name, "");
                    if location == app.local.path {
                        item = item.child(glyph(Icon::Check, p.ink_2).size(px(17.)))
                    }
                    m.add(item, move |d| {
                        d.app.active = Side::Local;
                        d.app.apply(Action::Navigate(Side::Local, location.clone()))
                    })
                }
            }
            Menu::Host => {
                let address = app
                    .hosts
                    .iter()
                    .find(|h| h.alias == app.target)
                    .map(|h| h.detail())
                    .filter(|d| *d != app.target);
                m.heading(address.unwrap_or_else(|| app.target.clone()));
                m.copy("Copy server address", app.target.clone());
                if let Some(session) = &app.connection {
                    m.heading(session.transport().label());
                    if let Some(account) = session.account.clone() {
                        let item = m.item(Icon::Trash, "Forget saved password", "");
                        m.add(item, move |d| d.app.forget_password(account.clone()));
                    }
                    if let Some(fingerprint) = &session.fingerprint {
                        m.copy("Copy server fingerprint", fingerprint.clone());
                    }
                }
                m.ask(
                    Icon::Bookmark,
                    "Save site…",
                    "",
                    Dialog::SiteName(None, app.target.clone()),
                    app.target.clone(),
                );
                m.action(Icon::Refresh, "Reconnect", "", Action::Reconnect);
                m.action(Icon::Eject, "Disconnect", "", Action::Disconnect);
                m.gap();
                m.action(Icon::Search, "Switch host…", "Ctrl K", Action::ChooseHost)
            }
            Menu::Pair => {
                m.heading(format!(
                    "{} and {} on {}",
                    workspace::leaf(&app.local.path),
                    workspace::leaf(&app.remote.path),
                    app.target
                ));
                if self.comparing() {
                    m.action(Icon::Close, "Stop comparing", "Esc", Action::CloseCompare)
                } else {
                    m.action(
                        Icon::Swap,
                        "Compare folders",
                        "Ctrl Shift S",
                        Action::Compare,
                    )
                }
                if let Some(pair) = app.pair() {
                    if let Some(saved) = app.book.pairs.iter().find(|p| p.same(&pair)) {
                        m.action(
                            Icon::Bookmark,
                            "Remove this pair",
                            "",
                            Action::Forget(saved.clone()),
                        )
                    } else {
                        m.ask(
                            Icon::Bookmark,
                            "Save as a pair…",
                            "Ctrl D",
                            Dialog::Pin,
                            pair.name,
                        )
                    }
                }
                m.gap();
                m.toggle("Browse together", app.linked.is_some(), |d| {
                    d.app.apply(Action::ToggleLink);
                    d.menu = None
                });
            }
            Menu::RemovePair(i) => {
                if let Some(pair) = app.book.pairs.get(i) {
                    m.action(
                        Icon::Bookmark,
                        "Remove pair",
                        "",
                        Action::Forget(pair.clone()),
                    )
                }
            }
            Menu::File(s, i) => self.file_menu(&mut m, s, i),
            Menu::Folder(s) => {
                let pane = app.pane(s);
                if self.comparing() {
                    m.action(Icon::Close, "Stop comparing", "Esc", Action::CloseCompare)
                } else {
                    m.ask(
                        Icon::NewFolder,
                        "New folder…",
                        "Ctrl Shift N",
                        Dialog::NewFolder(s),
                        String::new(),
                    );
                    m.action(Icon::Clipboard, "Paste", "Ctrl V", Action::Paste(s));
                    if pane.path.parent().is_some() {
                        m.action(
                            Icon::Up,
                            "Parent folder",
                            "Alt ↑",
                            Action::History(s, Nav::Go),
                        )
                    }
                    m.ask(
                        Icon::GoTo,
                        "Go to folder…",
                        "Ctrl L",
                        Dialog::GoTo(s),
                        pane.path.label(),
                    );
                    m.ask(
                        Icon::Search,
                        "Find in folders…",
                        "Ctrl Shift F",
                        Dialog::Find(s),
                        String::new(),
                    );
                    m.action(Icon::Refresh, "Refresh", "Ctrl R", Action::Refresh(s));
                }
                m.gap();
                m.copy("Copy folder path", pane.path.label());
                if let Location::Local(path) = &pane.path {
                    m.action(
                        Icon::Open,
                        "Show in file manager",
                        "",
                        Action::Reveal(path.clone()),
                    )
                }
                if !self.comparing() {
                    m.gap();
                    m.toggle("Show hidden files", pane.show_hidden, move |d| {
                        d.app.apply(Action::ToggleHidden(s))
                    });
                }
                if !app.view.sidebar_visible {
                    m.gap();
                    m.ask(
                        Icon::Sliders,
                        "Settings…",
                        "Ctrl ,",
                        Dialog::Settings,
                        String::new(),
                    );
                }
            }
        }
        let x = (f32::from(pos.x)
            - if matches!(menu, Menu::Folder(_) | Menu::Settings | Menu::Protocols(_)) {
                width - 20.
            } else {
                12.
            })
        .clamp(8., (self.layout.width - width - 8.).max(8.));
        let y = f32::from(pos.y);
        let below = y < self.layout.height * 0.52;
        let edge = if y < 40. {
            42.
        } else if below {
            y + 4.
        } else {
            self.layout.height - y + 5.
        };
        let popup = surface(p)
            .absolute()
            .left(px(x))
            .w(px(width))
            .when(below, |r| r.top(px(edge)))
            .when(!below, |r| r.bottom(px(edge)))
            .child(
                div()
                    .id("options-list")
                    .max_h(px((self.layout.height - edge - 10.).max(80.)))
                    .overflow_y_scroll()
                    .child(m.list),
            )
            .on_mouse_down_out(cx.listener(|d, _, _, cx| {
                d.menu = None;
                cx.notify()
            }));
        div().absolute().inset_0().occlude().child(popup)
    }

    fn file_menu(&self, m: &mut MenuList, s: Side, i: usize) {
        let pane = self.app.pane(s);
        if i >= pane.visible.len() || self.comparing() {
            return;
        }
        let entry = pane.at(i);
        if s == Side::Local {
            m.action(
                Icon::ArrowRight,
                if self.connected() {
                    format!("Upload to {}", self.app.target)
                } else {
                    "Choose a server…".into()
                },
                "Ctrl ↵",
                Action::Send(s),
            )
        } else {
            m.action(Icon::ArrowLeft, "Download", "Ctrl ↵", Action::Send(s))
        }
        m.gap();
        m.action(Icon::Copy, "Copy", "Ctrl C", Action::Copy(s, false));
        if s == Side::Remote {
            m.action(
                Icon::Copy,
                "Copy for file manager",
                "",
                Action::Copy(s, true),
            );
            for host in self.app.pool.keys().filter(|h| **h != self.app.target) {
                if let Some(place) = self.app.visited.get(host) {
                    m.action(
                        Icon::Host,
                        format!("Copy to {host}"),
                        "",
                        Action::SendTo(s, Node::Remote(host.clone(), place.remote.clone())),
                    );
                }
            }
        }
        let provider = self.app.node(s).storage(&self.app.pool);
        if pane.selected.len() > 1
            && !(provider.is_some_and(|p| p.protocol == crate::destination::service::Protocol::S3)
                && pane.selection().any(|e| e.kind == Kind::Folder))
        {
            let line = m.item(Icon::Rename, "Add prefix…", "");
            m.add(line, move |d| {
                d.ask(Dialog::Prefix(d.app.selected_items(s)), "")
            });
        }
        if (match s {
            Side::Local => cfg!(unix),
            Side::Remote => provider.is_none(),
        }) && !pane.selected.is_empty()
            && pane
                .selection()
                .all(|e| matches!(e.kind, Kind::File | Kind::Folder))
        {
            let line = m.item(Icon::Sliders, "Permissions…", "");
            m.add(line, move |d| {
                d.ask(Dialog::Permissions(d.app.selected_items(s)), "")
            });
        }
        if pane.selected.len() != 1 {
            return;
        }
        m.gap();
        if self.connected() {
            let match_item = m.item(Icon::Swap, "Find on other side", "Ctrl G");
            m.add(match_item, move |d| d.find_counterpart(s));
        }
        if entry.kind == Kind::File {
            m.action(Icon::Eye, "Quick preview", "Space", Action::Preview(s, i));
            if let Ok(node) = self.app.node(s).child(&entry.name) {
                m.action(Icon::Rename, "Edit…", "Ctrl E", Action::EditFile(node))
            }
        }
        if s == Side::Local || matches!(entry.kind, Kind::Folder | Kind::Link) {
            m.action(Icon::Open, "Open", "↵", Action::Open(s, i))
        }
        m.gap();
        m.ask(
            Icon::Rename,
            "Rename…",
            "F2",
            Dialog::Rename(s, entry.name.clone()),
            entry.name.clone(),
        );
        m.copy("Copy path", pane.path.child(&entry.name).label());
        m.gap();
        m.ask(
            Icon::Trash,
            "Delete…",
            "Del",
            Dialog::Delete(s, entry.name.clone(), entry.kind),
            String::new(),
        );
    }

    pub(super) fn settings(&self, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let mut m = MenuList::new(cx, p);
        let app = &self.app;
        m.ask(
            Icon::Bookmark,
            "Saved sites…",
            "",
            Dialog::Sites,
            String::new(),
        );
        m.toggle("Remember activity", !app.book.private, |d| {
            d.app.apply(Action::TogglePrivacy)
        });
        m.toggle("Reduce motion", app.view.preferences.reduce_motion, |d| {
            let v = &mut d.app.view.preferences;
            v.reduce_motion = !v.reduce_motion;
            v.save();
        });
        m.toggle("Always use OpenSSH", app.view.preferences.system_ssh, |d| {
            let v = &mut d.app.view.preferences;
            v.system_ssh = !v.system_ssh;
            v.save();
        });
        m.toggle("Look for tailnet devices", app.view.connect.tailnet, |d| {
            d.app.apply(if d.app.view.connect.tailnet {
                Action::ForgetDevices
            } else {
                Action::LoadDevices
            })
        });
        m.gap();
        m.toggle(
            "Verify copies by reading back",
            app.view.preferences.verify_copies,
            |d| {
                let v = &mut d.app.view.preferences;
                v.verify_copies = !v.verify_copies;
                v.save();
            },
        );
        m.ask(
            Icon::Sliders,
            "Transfer speed…",
            "",
            Dialog::Bandwidth,
            app.view.preferences.bandwidth_kib.to_string(),
        );
        m.gap();
        if !app.edits.is_empty() {
            m.ask(
                Icon::Documents,
                "Open edits…",
                "",
                Dialog::Edits,
                String::new(),
            )
        }
        m.ask(
            Icon::Rename,
            "Text editor…",
            "",
            Dialog::Editor,
            app.book.editor.clone().unwrap_or_default(),
        );
        m.action(Icon::Refresh, "Reload SSH hosts", "", Action::ReloadHosts);
        if !app.book.recent.is_empty() || !app.jobs.is_empty() {
            m.action(
                Icon::Trash,
                "Clear recent activity",
                "",
                Action::ClearHistory,
            )
        }
        m.gap();
        m.heading("Appearance");
        let mut choices = row().h(px(30.)).flex_none().px(px(5.)).gap(px(3.));
        for (text, mode) in [
            ("System", None),
            ("Light", Some(false)),
            ("Dark", Some(true)),
        ] {
            let tab = button(text, p).when(app.view.preferences.dark == mode, |s| {
                s.bg(p.pill).font_weight(STRONG)
            });
            choices = choices.child(tab.tap(text, cx, move |d| {
                d.app.view.preferences.dark = mode;
                d.app.view.preferences.save()
            }))
        }
        m.list.child(choices)
    }
}
