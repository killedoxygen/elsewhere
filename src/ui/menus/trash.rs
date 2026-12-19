use super::*;

impl Desktop {
    pub(super) fn trash_menu(&self, m: &mut MenuList, start: usize) {
        const PAGE: usize = 32;
        m.heading(if cfg!(target_os = "macos") {
            "Moved to Trash by Elsewhere"
        } else {
            "Trash"
        });
        if self.app.changes.busy() {
            return m.say("Finishing a file operation…");
        }
        let items = match self.trash.as_ref().and_then(|list| list.get()) {
            None => return m.say("Reading Trash…"),
            Some(Err(e)) => return m.say(format!("{e:#}")),
            Some(Ok(items)) if items.is_empty() => return m.say("No items to restore."),
            Some(Ok(items)) => items,
        };
        let at = self.menu.unwrap().1;
        if start > 0 {
            m.run(Icon::Back, "Newer items", move |d| {
                d.open_menu(Menu::Trash(start - PAGE), at)
            });
        }
        for item in items.iter().skip(start).take(PAGE) {
            let item = item.clone();
            let name = item.path.file_name().unwrap_or_default().to_string_lossy();
            let date = chrono::DateTime::from_timestamp(item.deleted, 0)
                .map(|t| {
                    t.with_timezone(&chrono::Local)
                        .format("%b %d %Y, %H:%M:%S")
                        .to_string()
                })
                .unwrap_or_default();
            // Same-name deletions need both the original folder and the date.
            // An inline note disappears entirely when the row gets narrow.
            let p = m.p;
            let title: SharedString = format!("Put Back {name}").into();
            let full = item.path.display().to_string();
            let parent = item.path.parent().unwrap_or(&item.path);
            let path = words::paths::local(&parent.to_string_lossy());
            let description = format!("{date} · {}", parent.display());
            let command = m.command_row(
                title.clone(),
                None,
                |active| {
                    col()
                        .flex_none()
                        .rounded(px(kit::radius::CONTROL))
                        .px(px(8.))
                        .py(px(5.))
                        .when(active, |s| s.bg(p.raised_hover))
                        .hover(move |s| s.bg(p.raised_hover))
                        .child(
                            row()
                                .gap(px(8.))
                                .child(
                                    label(title)
                                        .flex_1()
                                        .font_weight(STRONG)
                                        .text_ellipsis_middle(),
                                )
                                .child(caption(date, p).flex_none()),
                        )
                        .child(detail(path, p.ink_2).text_ellipsis_start())
                },
                move |d, _, _| {
                    d.menu = None;
                    d.app.put_back(item.clone());
                },
            );
            m.push(command.aria_description(description).hint(full, p));
        }
        if items.len() > start + PAGE {
            m.run(Icon::Forward, "Older items", move |d| {
                d.open_menu(Menu::Trash(start + PAGE), at)
            });
        }
    }
}
