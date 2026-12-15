//! A fixed window rail and search field above one scrolling document.
use super::*;
use column::Column;
use kit::{radius, window};

impl Desktop {
    pub(in crate::ui) fn settings_page(&self, page: &Page, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let column = Column::new(self.layout.width, self.layout.shelf);
        let frame = col()
            .flex_1()
            .h_full()
            .bg(p.surface)
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Back),
                cx.listener(|d, _, _, cx| {
                    d.settings_back();
                    cx.notify();
                }),
            )
            .child(self.settings_rail(&column, cx));
        if let Some(keys) = &page.shortcuts {
            return frame.child(Reveal::Inline.show(
                "keys-page",
                self.shortcuts_page(keys, column.width, column.inset, cx),
            ));
        }
        let Column { width, inset, .. } = column;
        let title = page.title();
        let changelog = page.parent.is_some();
        let title_width = if changelog { 136. } else { 112. };
        let header = row()
            .ml(px(inset))
            .w(px(width))
            .flex_none()
            .justify_between()
            .h(px(column.header_height))
            .child(
                word(title)
                    .text_size(px(23.))
                    .line_height(px(30.))
                    .font_weight(STRONG)
                    .id("settings-title")
                    .role(Role::Heading)
                    .aria_level(1)
                    .aria_label(title),
            )
            .child(self.settings_search(page, (width - title_width).min(254.), cx));
        let mut rows = col()
            .flex_1()
            .w_full()
            .pl(px(inset - ROW_INSET))
            .pb(px(12.))
            .id(if changelog {
                "changelog-scroll"
            } else {
                "settings-scroll"
            })
            .track_scroll(&page.list.nav.scroll)
            .overflow_y_scroll();
        let contents = if changelog {
            self.change_rows(page, width, cx)
        } else {
            self.preference_rows(page, width, cx)
        };
        if contents.is_empty() {
            rows = rows.child(
                col()
                    .ml(px(ROW_INSET))
                    .w(px(width))
                    .pt(px(24.))
                    .gap(px(8.))
                    .child(self.sentence(
                        if changelog {
                            "No matching releases"
                        } else {
                            "No matching settings"
                        },
                        "Try another search",
                    ))
                    .child(row().child(kit::secondary("Clear search", p).tap(
                        "clear-empty",
                        cx,
                        Self::clear_settings_search,
                    ))),
            );
        } else {
            rows = rows.children(contents);
        }
        frame.child(
            Reveal::Inline.show(
                if changelog {
                    "changelog-page"
                } else {
                    "settings-page"
                },
                col()
                    .flex_1()
                    .child(header)
                    .child(rows)
                    .id("settings-page-body")
                    .role(Role::Group)
                    .aria_label(title),
            ),
        )
    }

    fn preference_rows(&self, page: &Page, width: f32, cx: &Context<Self>) -> Vec<Div> {
        let p = self.palette;
        // Hover fills extend past the text so labels line up with the page title.
        let row_width = width + 2. * ROW_INSET;
        let items = self.settings_items(&page.list.query);
        let mut contents = Vec::with_capacity(items.len());
        let mut previous = None;
        for (index, item) in items.iter().enumerate() {
            let first = previous != Some(item.section);
            previous = Some(item.section);
            // Keep each heading with its first row so scroll indices match the items.
            let mut section = col()
                .flex_none()
                .w(px(row_width))
                .when(index + 1 == items.len(), |s| s.pb(px(12.)))
                .when(first && index > 0, |s| s.mt(px(20.)));
            if first {
                let (title, icon) = item.section.heading();
                section = section.child(
                    row()
                        .px(px(ROW_INSET))
                        .gap(px(9.))
                        .h(px(30.))
                        .flex_none()
                        .child(kit::folder_mark(icon, item.section.paper(p), rgb(0x221f20)))
                        .child(word(title).font_weight(STRONG).text_size(px(14.5)))
                        .id(title)
                        .role(Role::Heading)
                        .aria_level(2)
                        .aria_label(title),
                );
            }
            let content = if let Some(clear) = page.confirm.filter(|clear| clear.row() == item.name)
            {
                self.history_confirm(clear, cx)
            } else if let Control::Edit(value) = item.control
                && let Some(draft) = page.draft.as_ref().filter(|draft| draft.value == value)
            {
                self.setting_editor(item.name, draft, cx)
            } else if matches!(item.control, Control::Themes) {
                self.themes(page, cx)
            } else {
                self.preference(item, page, row_width, cx)
            };
            contents.push(section.child(content));
        }
        contents
    }

    fn settings_rail(&self, column: &Column, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let l = &self.layout;
        let room = l.width - l.shelf;
        let back = self.settings_back_label();
        let toggle = !self.view.shelf && l.width >= WITH_SHELF;
        let lead = if cfg!(target_os = "macos") {
            (window::LIGHTS - l.shelf).max(8.)
        } else {
            8.
        };
        // The page actions follow the column. Window controls stay at the
        // edges and the spare space on either side remains draggable.
        let end = 8.
            + if self.chrome.buttons {
                window::BUTTONS
            } else {
                0.
            };
        let after = (room - column.inset - column.width - end - 7.).max(0.);
        let mut rail = row()
            .h(px(metric::TOOLBAR))
            .flex_none()
            .pl(px(lead))
            .pr(px(8.));
        if toggle {
            rail = rail.child(
                control(Icon::Sidebar, p)
                    .mr(px(4.))
                    .tap("show-shelf", cx, Self::toggle_shelf)
                    .role(Role::Button)
                    .aria_label("Show sidebar")
                    .tooltip(hint(self.keys("Show sidebar", "B"), p)),
            );
        } else if self.view.shelf {
            let before = (column.inset - lead - 12.).max(0.);
            rail = rail
                .child(
                    window::grip("settings-leading", cx)
                        .flex_none()
                        .w(px(before)),
                )
                .child(
                    row()
                        .h(px(metric::CONTROL))
                        .px(px(6.))
                        .gap(px(3.))
                        .rounded(px(radius::CONTROL))
                        .hover(move |s| s.bg(p.hover))
                        .child(glyph(Icon::Back, p.ink_2).size(px(19.)))
                        .child(detail(back, p.ink_2))
                        .tap(back, cx, Self::settings_back)
                        .role(Role::Button)
                        .aria_label(back)
                        .tooltip(hint(format!("{back}   Esc"), p)),
                );
        }
        rail = rail
            .child(window::grip("settings-grip", cx))
            .when(self.shortcuts().is_none(), |s| {
                s.child(
                    row()
                        .flex_none()
                        .gap(px(7.))
                        .h(px(metric::CONTROL))
                        .px(px(7.))
                        .rounded(px(radius::CONTROL))
                        .hover(move |s| s.bg(p.hover))
                        .when(room > 460., |s| {
                            s.child(detail("Keyboard shortcuts", p.ink_2))
                        })
                        .child(kit::cap("?", p))
                        .tap("keyboard-shortcuts", cx, Self::open_shortcuts)
                        .role(Role::Button)
                        .aria_label("Keyboard shortcuts"),
                )
            })
            .child(
                window::grip("settings-trailing", cx)
                    .flex_none()
                    .w(px(after)),
            );
        if self.chrome.buttons {
            rail = rail.child(window::buttons(self.chrome.maximized, p, cx));
        }
        rail
    }

    fn clear_settings_search(&mut self) {
        if let Some(page) = &mut self.settings {
            page.filter(String::new());
            page.search();
        }
    }

    fn settings_search(&self, page: &Page, width: f32, cx: &Context<Self>) -> Stateful<Div> {
        let p = self.palette;
        let active = self.editing == Some(Field::SettingsSearch);
        kit::address(p)
            .w(px(width))
            .h(px(32.))
            .gap(px(2.))
            .pl(px(8.))
            .pr(px(6.))
            .rounded(px(radius::FIELD))
            .when(active, |s| kit::ring(s, p.focus))
            .child(glyph(Icon::Search, p.ink_2).size(px(19.)))
            .child(self.editor(Field::SettingsSearch, &page.list.query, page.hint()))
            .when(
                !active && page.list.query.is_empty() && width >= 210.,
                |s| s.child(kit::caps("Ctrl F", p).mr(px(4.))),
            )
            .when(!page.list.query.is_empty(), |s| {
                s.child(
                    control(Icon::Close, p)
                        .size(px(24.))
                        .tap("clear-search", cx, Self::clear_settings_search)
                        .role(Role::Button)
                        .aria_label("Clear search"),
                )
            })
            .tap("settings-search", cx, |d: &mut Self| {
                if let Some(page) = &mut d.settings
                    && !page.searching
                {
                    page.search()
                }
            })
            .cursor_text()
            .role(Role::Button)
            .aria_label(page.hint())
    }
}
