//! A path as the steps that lead to it.
use explorer::Location;

pub struct Crumb {
    pub name: String,
    pub location: Location,
}

/// Reach the root even when the path passes through Home.
pub fn trail(path: &Location, home: &Location) -> Vec<Crumb> {
    let mut steps = Vec::new();
    let mut next = Some(path.clone());
    while let Some(location) = next {
        let name = if &location == home {
            "Home".to_owned()
        } else {
            match &location {
                Location::Local(p) if p == std::path::Path::new("/") => "Root".to_owned(),
                Location::Local(p) => p
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| p.display().to_string()),
                Location::Remote(p) if p == "/" => "Root".to_owned(),
                Location::Remote(p) => p.rsplit('/').next().unwrap_or(p).to_owned(),
            }
        };
        next = location.parent();
        steps.push(Crumb { name, location });
    }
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
}
