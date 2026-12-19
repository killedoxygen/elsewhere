//! A path as the steps that lead to it.
use explorer::Location;

pub struct Crumb {
    pub name: String,
    pub location: Location,
}

pub fn name(location: &Location, home: &Location) -> String {
    if location == home {
        return "Home".to_owned();
    }
    match location {
        Location::Local(p) if p == std::path::Path::new("/") => "Root".to_owned(),
        Location::Local(p) => p
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| p.display().to_string()),
        Location::Remote(p) if p == "/" => "Root".to_owned(),
        Location::Remote(p) => p
            .trim_end_matches('/')
            .rsplit('/')
            .next()
            .unwrap_or(p)
            .to_owned(),
    }
}

/// Start with the visible folder so the toolbar can stop as soon as it fills.
pub fn upward<'a>(path: &Location, home: &'a Location) -> impl Iterator<Item = Crumb> + 'a {
    std::iter::successors(Some(path.clone()), Location::parent).map(move |location| Crumb {
        name: name(&location, home),
        location,
    })
}

/// The menu reaches the root even when the path passes through Home.
pub fn trail(path: &Location, home: &Location) -> Vec<Crumb> {
    let mut steps: Vec<_> = upward(path, home).collect();
    steps.reverse();
    steps
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_is_a_waypoint_not_a_navigation_boundary() {
        let home = Location::Remote("/home/demo".into());
        let names = |path: &str| {
            trail(&Location::Remote(path.into()), &home)
                .into_iter()
                .map(|c| c.name)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            names("/home/demo/sites/atlas"),
            ["Root", "home", "Home", "sites", "atlas"]
        );
        assert_eq!(names("/var/www"), ["Root", "var", "www"]);
        assert_eq!(names("/home/demo"), ["Root", "home", "Home"]);
    }

    #[test]
    fn nearest_links_keep_native_paths_and_remote_names() {
        let home = Location::Local(std::env::temp_dir());
        let folder = home.child("Project").child("Final files");
        let mut steps = upward(&folder, &home);
        assert_eq!(steps.next().unwrap().name, "Final files");
        assert_eq!(steps.next().unwrap().location, home.child("Project"));
        assert_eq!(steps.next().unwrap().name, "Home");
        let remote = Location::Remote("/data/a\\b/".into());
        assert_eq!(name(&remote, &home), "a\\b");
    }
}
