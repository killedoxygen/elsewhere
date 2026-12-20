//! A path as the steps that lead to it.
use explorer::Location;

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

/// Nearest first. Home is a waypoint on the way to the root.
pub fn parents(path: &Location) -> impl Iterator<Item = Location> {
    std::iter::successors(path.parent(), Location::parent)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_is_a_waypoint_not_a_navigation_boundary() {
        let home = Location::Remote("/home/demo".into());
        let names = |path: &str| {
            parents(&Location::Remote(path.into()))
                .map(|at| name(&at, &home))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            names("/home/demo/sites/atlas"),
            ["sites", "Home", "home", "Root"]
        );
        assert_eq!(names("/var/www"), ["var", "Root"]);
        assert_eq!(names("/home/demo"), ["home", "Root"]);
        assert!(names("/").is_empty());
    }

    #[test]
    fn nearest_links_keep_native_paths_and_remote_names() {
        let home = Location::Local(std::env::temp_dir());
        let folder = home.child("Project").child("Final files");
        let mut steps = parents(&folder);
        assert_eq!(name(&folder, &home), "Final files");
        assert_eq!(steps.next().unwrap(), home.child("Project"));
        assert_eq!(name(&steps.next().unwrap(), &home), "Home");
        let remote = Location::Remote("/data/a\\b/".into());
        assert_eq!(name(&remote, &home), "a\\b");
    }
}
