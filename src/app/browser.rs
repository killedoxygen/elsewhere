use super::*;
use crate::files::{self, Edit};
use anyhow::Context;
impl App {
    pub fn pane(&self, side: Side) -> &Pane {
        match side {
            Side::Local => &self.local,
            Side::Remote => &self.remote,
        }
    }
    pub fn pane_mut(&mut self, side: Side) -> &mut Pane {
        match side {
            Side::Local => &mut self.local,
            Side::Remote => &mut self.remote,
        }
    }

    pub fn navigate(&mut self, side: Side, nav: Nav, dest: Location) {
        self.list(side, nav, dest, !matches!(nav, Nav::Refresh));
    }
    pub(super) fn list(&mut self, side: Side, nav: Nav, dest: Location, follow: bool) {
        if !matches!(nav, Nav::Refresh) {
            self.close_comparison();
        }
        let conn = if side == Side::Remote {
            if self.connection.is_none() {
                return;
            }
            self.connection.clone()
        } else {
            None
        };
        let pane = self.pane_mut(side);
        pane.generation += 1;
        let generation = pane.generation;
        pane.loading = true;
        let prepare = pane.prepare(nav);
        let send = self.send.clone();
        self.runtime.spawn(async move {
            let result = async {
                let (path, entries) = files::list(&dest, conn.as_deref()).await?;
                files::prepare(prepare, path, entries).await
            }
            .await
            .with_context(|| format!("Could not open {}", dest.label()));
            send.send(Event::Listed(side, generation, nav, follow, result));
        });
    }

    pub fn refresh(&mut self, side: Side) {
        self.navigate(side, Nav::Refresh, self.pane(side).path.clone());
    }
    pub fn history(&mut self, side: Side, nav: Nav) {
        let pane = self.pane(side);
        let path = match nav {
            Nav::Back => pane.back.last().cloned(),
            Nav::Forward => pane.forward.last().cloned(),
            _ => pane.path.parent(),
        };
        if let Some(path) = path {
            self.navigate(side, nav, path);
        }
    }
    pub fn open_row(&mut self, side: Side, row: usize) {
        let pane = self.pane(side);
        if row >= pane.visible.len() {
            return;
        }
        let entry = pane.at(row);
        let path = pane.path.child(&entry.name);
        match entry.kind {
            Kind::Folder | Kind::Link => self.navigate(side, Nav::Go, path),
            Kind::File => match path {
                Location::Local(file) => {
                    if let Err(err) = open::that_detached(file) {
                        self.notice(err.to_string());
                    }
                }
                Location::Remote(_) => {
                    self.remote.select(row, false, false);
                    self.enqueue(side);
                }
            },
            _ => self.notice("This file type cannot be opened."),
        }
    }

    pub fn edit(&mut self, side: Side, op: Edit) {
        let path = self.pane(side).path.clone();
        let conn = self.connection.clone();
        let owner = self.target.clone();
        let send = self.send.clone();
        self.runtime.spawn(async move {
            let result = files::edit(&path, conn.as_deref(), op).await;
            send.send(Event::Edited(side, owner, path, result));
        });
    }

    pub(super) fn mark_changed(&mut self, side: Side) {
        if self.pane(side).loading {
            self.pane_mut(side).dirty = true;
        } else {
            self.refresh(side);
        }
    }
}
