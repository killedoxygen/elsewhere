//! Folder shortcuts shared by the sidebar, tab menus and destination picker.
use crate::ui::Desktop;
use engine::{
    address::Request,
    tailscale::{Device, Devices},
    transfer::Node,
};
use gpui::SharedString;
use kit::Icon;
use std::path::PathBuf;

#[derive(Clone)]
pub struct Place {
    pub name: SharedString,
    pub icon: Icon,
    pub node: Node,
    pub pin: Option<usize>,
}

impl Place {
    pub fn label(&self) -> String {
        match self.node.host() {
            Some(host) => format!("{} on {host}", self.name),
            None => self.name.to_string(),
        }
    }

    pub fn new(name: impl Into<SharedString>, icon: Icon, node: Node) -> Self {
        Self {
            name: name.into(),
            icon,
            node,
            pin: None,
        }
    }
}

/// A pin inside Documents takes precedence over Documents, Home and the drive.
pub(in crate::ui) fn nearest(places: &[Place], folder: &Node) -> Option<usize> {
    let mut best: Option<usize> = None;
    for (index, place) in places.iter().enumerate() {
        if folder.at_or_within(&place.node)
            && best.is_none_or(|i| place.node.within(&places[i].node))
        {
            best = Some(index);
        }
    }
    best
}

/// Keep local directory checks out of the render loop.
pub fn all(kept: &[PathBuf]) -> Vec<Place> {
    let mut places = Vec::new();
    for (name, icon, path) in [
        ("Home", Icon::Home, dirs::home_dir()),
        ("Desktop", Icon::Desktop, dirs::desktop_dir()),
        ("Documents", Icon::Documents, dirs::document_dir()),
        ("Downloads", Icon::Downloads, dirs::download_dir()),
        ("Pictures", Icon::Pictures, dirs::picture_dir()),
    ] {
        if let Some(path) = path
            && path.is_dir()
        {
            places.push(Place::new(name, icon, Node::Local(path)));
        }
    }
    #[cfg(unix)]
    places.push(Place::new(
        "Filesystem",
        Icon::Drive,
        Node::Local("/".into()),
    ));
    #[cfg(windows)]
    if let Some(path) =
        dirs::home_dir().and_then(|p| p.ancestors().last().map(std::path::Path::to_path_buf))
    {
        places.push(Place::new("System drive", Icon::Drive, Node::Local(path)));
    }
    for (i, path) in kept.iter().enumerate() {
        add_folder(&mut places, Node::Local(path.clone()), Some(i));
    }
    places
}

/// A pinned shortcut takes precedence over a suggestion for the same folder.
pub fn add_folder(places: &mut Vec<Place>, node: Node, pin: Option<usize>) {
    let mut place = match places.iter().position(|p| p.node == node) {
        Some(i) if pin.is_some() && places[i].pin.is_none() => places.remove(i),
        Some(_) => return,
        None => Place::new(node.location().leaf(), Icon::Folder, node),
    };
    if pin.is_some() {
        place.icon = Icon::Bookmark;
        place.pin = pin;
    }
    let at = places
        .iter()
        .position(|p| p.icon == Icon::Drive)
        .unwrap_or(places.len());
    places.insert(at, place);
}

impl Desktop {
    pub(in crate::ui) fn places_on(&self, host: Option<&str>) -> Vec<Place> {
        let Some(host) = host else {
            return self.volumes.include(self.view.places.clone());
        };
        let (home, folders) = self.app.home_places(host).unwrap_or(("~", &[]));
        let remote = |path| Node::Remote(host.to_owned(), path);
        let mut places = vec![Place::new("Home", Icon::Home, remote(home.into()))];
        for name in folders {
            let icon = match name.as_str() {
                "Desktop" => Icon::Desktop,
                "Documents" => Icon::Documents,
                "Downloads" => Icon::Downloads,
                "Pictures" => Icon::Pictures,
                _ => Icon::Folder,
            };
            let node = remote(explorer::join(home, name));
            places.push(Place::new(name.clone(), icon, node));
        }
        if home != "/" {
            places.push(Place::new("Filesystem", Icon::Drive, remote("/".into())));
        }
        let prefs = &self.app.preferences;
        for (i, pin) in prefs.remote_pins.iter().enumerate() {
            if pin.host() == Some(host) {
                add_folder(&mut places, pin.clone(), Some(prefs.kept.len() + i));
            }
        }
        places
    }

    pub(in crate::ui) fn devices(&self) -> &[Device] {
        match &self.app.devices {
            Devices::Ready(list) if self.view.tailnet => list,
            _ => &[],
        }
    }

    pub(in crate::ui) fn device(&self, host: &str) -> (Icon, String) {
        let app = &self.app;
        let name = super::paths::host_label(&app.book, host);
        let devices = self.devices();
        if name == host
            && let Some(peer) = devices.iter().find(|d| d.address == host)
        {
            let unique = devices.iter().filter(|d| d.name == peer.name).count() == 1;
            return (Icon::Devices, if unique { peer.name.clone() } else { name });
        }
        let icon = if app.book.production_site(host).is_some() {
            Icon::Warning
        } else if app.catalog.entry(host).is_some_and(|e| e.tailnet)
            || crate::model::catalog::tailnet_name(host).is_some()
        {
            Icon::Devices
        } else {
            Icon::Host
        };
        (icon, name)
    }

    /// Open sessions and lost tabs stay visible. Fill the remaining few
    /// suggestions from known destinations, without probing any of them.
    pub(in crate::ui) fn shelf_hosts(&self) -> Vec<Request> {
        let app = &self.app;
        let mut hosts = Vec::new();
        let mut seen = std::collections::HashSet::new();
        let sessions = app.pool.keys().map(String::as_str);
        let tabs = app.folders.iter().filter_map(|t| t.host());
        let pinned = app.preferences.remote_pins.iter().filter_map(Node::host);
        for host in sessions.chain(tabs).chain(pinned) {
            if seen.insert(host.to_owned()) {
                hosts.push(Request::new(host, None));
            }
        }
        let sites = app
            .book
            .sites
            .iter()
            .filter_map(|s| Request::parse(&s.address).ok());
        let aliases = app.hosts.iter().filter_map(|h| {
            let entry = app.catalog.entry(&h.alias)?;
            entry.reason.is_none().then(|| Request::new(&h.alias, None))
        });
        let peers = self
            .devices()
            .iter()
            .filter(|d| d.online)
            .map(|d| Request::new(&d.address, None));
        hosts.extend(
            sites
                .chain(peers)
                .chain(aliases)
                .filter(|r| seen.insert(r.host.clone()))
                .take(4),
        );
        hosts
    }
}
