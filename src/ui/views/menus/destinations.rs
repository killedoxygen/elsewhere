use super::*;
/// The local pane's chip: places on this computer.
pub fn places(ui: &mut Ui, cx: &mut Cx) {
    menu::begin(ui, 204.);
    let here = &cx.app.local.path;
    let mut go = None;
    for place in &cx.view.places {
        if Item::new(place.icon, place.name)
            .checked(&place.location == here)
            .show(ui)
            .clicked()
        {
            go = Some(place.location.clone());
            ui.close();
        }
    }
    if let Some(location) = go {
        cx.emit(Action::Navigate(Side::Local, location));
    }
}

/// The remote pane's chip: who you are connected to, then where else you could go.
pub fn host(ui: &mut Ui, cx: &mut Cx) {
    let app = cx.app;
    menu::begin(ui, 248.);
    let address = app
        .hosts
        .iter()
        .find(|h| h.alias == app.target)
        .map(|h| h.detail())
        .filter(|d| !d.is_empty())
        .unwrap_or_else(|| app.target.clone());
    menu::note(ui, Icon::Host, &address);
    if app.pool.len() > 1 {
        menu::caption(ui, "Connected");
        for host in app.pool.keys().filter(|h| **h != app.target) {
            if menu::item(ui, Icon::Host, host, "") {
                cx.emit(Action::Connect(host.clone()));
                ui.close();
            }
        }
    }
    let others: Vec<_> = app
        .hosts
        .iter()
        .filter(|h| !app.pool.contains_key(&h.alias))
        .take(6)
        .collect();
    if !others.is_empty() {
        menu::gap(ui);
        menu::caption(ui, "Switch to");
        for other in others {
            if menu::item(ui, Icon::Host, &other.alias, "") {
                cx.emit(Action::Connect(other.alias.clone()));
                ui.close();
            }
        }
    }
    if menu::item(
        ui,
        Icon::Search,
        "Another host…",
        &keys(ui, Modifiers::COMMAND, Key::K),
    ) {
        cx.emit(Action::ChooseHost);
        ui.close();
    }
    menu::gap(ui);
    if menu::item(ui, Icon::Refresh, "Reconnect", "") {
        cx.emit(Action::Reconnect);
        ui.close();
    }
    if Item::new(Icon::Eject, &format!("Disconnect from {}", app.target))
        .kind(menu::Kind::Danger)
        .show(ui)
        .clicked()
    {
        cx.emit(Action::Disconnect);
        ui.close();
    }
}
