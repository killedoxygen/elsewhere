//! Native associations are local to this desktop. Resolve only files requested
//! by virtualized rows, never the entire directory or a remote listing.
use super::*;
use std::{
    cell::RefCell,
    collections::HashSet,
    path::{Path, PathBuf},
};

#[cfg_attr(target_os = "linux", path = "apps/linux.rs")]
#[cfg_attr(target_os = "macos", path = "apps/macos.rs")]
#[cfg_attr(windows, path = "apps/windows.rs")]
mod native;

#[derive(Default)]
pub(super) struct Applications {
    known: HashMap<PathBuf, Option<SharedString>>,
    wanted: RefCell<HashSet<PathBuf>>,
    loading: Option<Task<()>>,
    pub hover: Option<Task<()>>,
    pub chooser: Option<Chooser>,
}

impl Applications {
    pub fn close_menu(&mut self) {
        self.hover = None;
        self.chooser = None;
    }

    pub fn name(&self, file: &Path) -> Option<SharedString> {
        if let Some(app) = self.known.get(file) {
            return app.clone();
        }
        self.wanted.borrow_mut().insert(file.to_owned());
        None
    }

    pub fn refresh(&mut self) {
        self.loading = None;
        self.wanted.get_mut().clear();
        self.known.clear();
    }
}

impl Desktop {
    pub(super) fn resolve_apps(&mut self, cx: &mut Context<Self>) {
        let wanted = self.apps.wanted.take();
        if self.apps.loading.is_some() || wanted.is_empty() {
            return;
        }
        if self.apps.known.len() >= 1024 {
            self.apps.known.clear();
        }
        self.apps.loading = Some(cx.spawn(async move |this, cx| {
            let resolved = cx
                .background_spawn(async move {
                    wanted
                        .into_iter()
                        .map(|path| {
                            let app = native::default_app(&path).map(SharedString::from);
                            (path, app)
                        })
                        .collect::<Vec<_>>()
                })
                .await;
            let _ = this.update(cx, |d, cx| {
                d.apps.known.extend(resolved);
                d.apps.loading = None;
                cx.notify();
            });
        }));
    }

    pub(super) fn find_apps(
        &mut self,
        path: PathBuf,
        row: usize,
        all: bool,
        w: &Window,
        cx: &mut Context<Self>,
    ) {
        let keyboard = w.last_input_was_keyboard();
        let file = path.clone();
        let task = cx.spawn(async move |this, cx| {
            let mut list = cx
                .background_spawn(async move { native::choices(&file, all) })
                .await;
            list.sort_by_cached_key(|a| (!a.default, a.name.to_lowercase()));
            let _ = this.update(cx, |d, cx| {
                if let Some(menu) = d.apps.chooser.as_mut() {
                    if keyboard && let Some(first) = list.first() {
                        menu.navigation.select(0, first.name.clone().into(), 0);
                    }
                    menu.apps = Some(list);
                    cx.notify();
                }
            });
        });
        self.apps.chooser = Some(Chooser {
            path,
            row,
            navigation: Default::default(),
            apex: (!keyboard).then(|| w.mouse_position()),
            close_at: None,
            apps: None,
            all,
            _task: task,
        });
    }
}

pub(super) struct Chooser {
    pub path: PathBuf,
    pub row: usize,
    pub navigation: menus::Navigation,
    pub apex: Option<Point<Pixels>>,
    pub close_at: Option<std::time::Instant>,
    pub all: bool,
    pub apps: Option<Vec<Application>>,
    _task: Task<()>,
}

pub(super) struct Application {
    pub name: String,
    pub default: bool,
    pub id: native::Id,
}

#[cfg(windows)]
pub(super) use native::choose;
pub(super) use native::launch;
