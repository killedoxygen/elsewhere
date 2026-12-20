//! Native associations are local to this desktop. Resolve only files requested
//! by virtualized rows, never the entire directory or a remote listing.
use super::*;
use explorer::view::Opener;
use std::{
    cell::RefCell,
    collections::HashSet,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

#[cfg_attr(target_os = "linux", path = "apps/linux.rs")]
#[cfg_attr(target_os = "macos", path = "apps/macos.rs")]
#[cfg_attr(windows, path = "apps/windows.rs")]
mod native;

#[derive(Default)]
pub(super) struct Applications {
    known: HashMap<PathBuf, Option<Opener>>,
    icons: Arc<Icons>,
    wanted: RefCell<HashSet<PathBuf>>,
    loading: Option<Task<()>>,
    #[cfg(not(windows))]
    pub chooser: Option<Chooser>,
}

impl Applications {
    pub fn name(&self, file: &Path) -> Option<SharedString> {
        self.opener(file).map(|app| app.name)
    }

    pub fn opener(&self, file: &Path) -> Option<Opener> {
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
        self.icons = Arc::default();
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
        let icons = self.apps.icons.clone();
        self.apps.loading = Some(cx.spawn(async move |this, cx| {
            let resolved = cx
                .background_spawn(async move {
                    wanted
                        .into_iter()
                        .map(|path| {
                            let app = native::default_app(&path, &icons);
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

    #[cfg(windows)]
    pub(super) fn open_with(&mut self, path: PathBuf, _: Point<Pixels>, _: &mut Context<Self>) {
        self.menu = None;
        self.app.open_using(path, native::choose);
    }

    #[cfg(not(windows))]
    pub(super) fn open_with(&mut self, path: PathBuf, at: Point<Pixels>, cx: &mut Context<Self>) {
        self.open_menu(Menu::OpenWith, at);
        self.find_apps(path, false, cx)
    }

    #[cfg(not(windows))]
    pub(super) fn find_apps(&mut self, path: PathBuf, all: bool, cx: &mut Context<Self>) {
        self.navigation = Default::default();
        let file = path.clone();
        let icons = self.apps.icons.clone();
        let task = cx.spawn(async move |this, cx| {
            let mut list = cx
                .background_spawn(async move { native::choices(&file, all, &icons) })
                .await;
            list.sort_by_cached_key(|a| (!a.default, a.opener.name.to_lowercase()));
            let _ = this.update(cx, |d, cx| {
                if let Some(menu) = d.apps.chooser.as_mut() {
                    menu.apps = Some(list);
                    cx.notify();
                }
            });
        });
        self.apps.chooser = Some(Chooser {
            path,
            apps: None,
            all,
            _task: task,
        });
    }
}

#[cfg(not(windows))]
pub(super) struct Chooser {
    pub path: PathBuf,
    pub all: bool,
    pub apps: Option<Vec<Application>>,
    _task: Task<()>,
}

type Artwork = Arc<RenderImage>;

/// Many files share one launcher. Extract and upload its artwork only once.
#[derive(Default)]
struct Icons(Mutex<HashMap<String, Option<Artwork>>>);

impl Icons {
    fn get(&self, key: &str, load: impl FnOnce() -> Option<Artwork>) -> Option<Artwork> {
        if let Some(icon) = self.0.lock().unwrap().get(key) {
            return icon.clone();
        }
        let icon = load();
        self.0.lock().unwrap().insert(key.to_owned(), icon.clone());
        icon
    }
}

#[cfg(not(windows))]
pub(super) struct Application {
    pub opener: Opener,
    pub default: bool,
    pub id: native::Id,
}

#[cfg(not(windows))]
pub(super) use native::launch;
