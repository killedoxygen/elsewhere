use super::*;

impl Desktop {
    pub(super) fn applications_menu(&self, m: &mut MenuList) {
        let Some(menu) = &self.apps.chooser else {
            return;
        };
        let path = &menu.path;
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        m.title("Open with", name.into_owned());
        let Some(apps) = &menu.apps else {
            return m.say("Finding applications…");
        };
        if apps.is_empty() {
            m.say("No suggested applications.");
        }
        for app in apps {
            let file = path.clone();
            let id = app.id.clone();
            let opener = &app.opener;
            let mut item = kit::line(m.p)
                .icon(opener.logo(20., m.p))
                .name(opener.name.clone());
            if app.default {
                item = item.trail(caption("Default", m.p));
            }
            m.add(item, move |d| {
                let id = id.clone();
                d.app
                    .open_using(file.clone(), move |file| apps::launch(file, &id));
            });
        }
        if menu.all {
            return;
        }
        let file = path.clone();
        m.gap();
        m.command(
            m.item(Icon::More, "Other applications…"),
            None,
            move |d, _, cx| {
                #[cfg(target_os = "linux")]
                d.find_apps(file.clone(), true, cx);
                #[cfg(target_os = "macos")]
                {
                    d.menu = None;
                    let file = file.clone();
                    PathPicker::File("Choose an application").open(cx, move |d, picked, _| {
                        match picked {
                            Ok(app) => d.app.open_using(file, move |file| apps::launch(file, &app)),
                            Err(()) => d.app.notice("Couldn’t open the application picker."),
                        }
                    });
                }
            },
        );
    }
}
