mod activity;
mod arrivals;
mod compare;
pub(super) mod connect;
mod details;
mod dialogs;
mod files;
mod keyboard;
mod menus;
mod operations;
mod queue_view;
mod sidebar;
mod sign_in;
mod sites;
mod versions;
pub(super) mod workspace;

use super::*;
use crate::{
    app::{Answer, Batch, Comparison, Status},
    files::{Kind, Location},
    pane::{Column, Nav, Side},
    transfer::{Node, Policy},
};
use icons::{Icon, glyph, object};
use model::{jobs, paths, picker, queue};

impl Desktop {
    // The topmost field owns the native input handler. Keep a covered field's
    // text visible when a second editor opens in a sheet above it.
    fn editor(&self, field: Field, value: &str) -> Div {
        let area = row().flex_1().h_full().overflow_hidden();
        if self.editing == Some(field) {
            area.child(self.input.clone())
        } else {
            area.child(label(value.to_owned()))
        }
    }

    fn open_menu(&mut self, menu: Menu, pos: Point<Pixels>) {
        self.menu = Some((menu, pos));
    }
    fn menu_button(
        &self,
        item: Div,
        id: &'static str,
        menu: Menu,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        item.id(id)
            .cursor_pointer()
            .on_click(cx.listener(move |this, e: &ClickEvent, _, cx| {
                cx.stop_propagation();
                this.open_menu(menu, e.position());
                cx.notify();
            }))
    }
}
