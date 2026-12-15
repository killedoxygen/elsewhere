//! Release notes share the settings frame, search field and back affordance.
use super::*;
use crate::model::updates::Entry;

impl Desktop {
    pub(super) fn open_changelog(&mut self) {
        if let Some(page) = &mut self.settings
            && page.parent.is_none()
        {
            page.parent = Some(std::mem::take(&mut page.list));
        }
    }

    pub(super) fn navigate_changes(&mut self, key: &str, shift: bool) {
        let Some(page) = &mut self.settings else {
            return;
        };
        let entries: Vec<_> = self.app.updates.changes(&page.list.query).collect();
        let nav = &mut page.list.nav;
        // A background check can insert a newer release while the page is open.
        // Always open the highlighted version, never its previous index.
        if matches!(key, "enter" | "space") {
            if let Some(note) = entries
                .iter()
                .find(|e| nav.selected_name(&e.version.to_string()))
            {
                self.app.open_local(note.url().into());
            }
        } else {
            let names: Vec<_> = entries.iter().map(|n| n.title.as_str()).collect();
            if let Some(i) = nav.choose(&names, key, shift) {
                nav.select(i, entries[i].version.to_string().into());
                nav.scroll.scroll_to_item(i);
            }
        }
    }

    pub(super) fn change_rows(&self, page: &Page, width: f32, cx: &Context<Self>) -> Vec<Div> {
        self.app
            .updates
            .changes(&page.list.query)
            .map(|entry| self.release_row(page, entry, width, cx))
            .collect()
    }

    fn release_row(&self, page: &Page, note: &Entry, width: f32, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let version = note.version.to_string();
        let focused = page.selected(&version);
        let date = note.date.map(|date| date.format("%b %-d, %Y").to_string());
        let target = note.url();
        let link = row()
            .gap(px(2.))
            .px(px(6.))
            .h(px(metric::CONTROL))
            .rounded(px(kit::radius::CONTROL))
            .when(focused, |s| s.bg(p.pill))
            .hover(move |s| s.bg(p.hover))
            .child(detail(format!("v{version}"), p.ink_2))
            .child(glyph(Icon::Open, p.ink_2).size(px(16.)))
            .tap(
                SharedString::from(format!("release-{version}")),
                cx,
                move |d: &mut Self| d.app.open_local(target.clone().into()),
            )
            .role(Role::Button)
            .aria_label(format!("View {version} on GitHub"))
            .aria_description(if note.installed() {
                format!("Installed. {}", note.summary)
            } else {
                note.summary.clone()
            })
            .when(focused, |s| s.aria_active_descendant())
            .tooltip(hint("View release on GitHub", p));
        let meta = row()
            .ml(px(-6.))
            .gap(px(8.))
            .child(link)
            .when(note.installed(), |s| {
                s.child(
                    row()
                        .gap(px(3.))
                        .child(glyph(Icon::Check, p.accent).size(px(17.)))
                        .child(detail("Installed", p.ink_2)),
                )
            })
            .child(div().flex_1())
            .when_some(date, |s, date| s.child(detail(date, p.ink_3)));
        col()
            .flex_none()
            .ml(px(ROW_INSET))
            .w(px(width))
            .pb(px(20.))
            .gap(px(4.))
            .child(
                div()
                    .text_size(px(15.))
                    .font_weight(STRONG)
                    .line_height(px(21.))
                    .child(note.title.clone())
                    .id(SharedString::from(format!("release-title-{version}")))
                    .role(Role::Heading)
                    .aria_level(2)
                    .aria_label(note.title.clone()),
            )
            .child(
                div()
                    .line_height(px(20.))
                    .text_color(p.ink_2)
                    .child(note.summary.clone()),
            )
            .child(meta)
    }
}
