use std::collections::BTreeMap;

use crate::apps::{App, read_apps};
use crate::dirs::Dirs;
use crate::types::{MimeType, add, read_types};

/// What is installed: the MIME types and the applications.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Catalog {
    types: BTreeMap<String, MimeType>,
    apps: BTreeMap<String, App>,
}

impl Catalog {
    /// Reads the MIME database and the desktop entries of the data folders. Whatever is
    /// malformed or over a bound is skipped. A type that an app opens and the database does not
    /// know is listed too, with no globs.
    pub fn load(dirs: &Dirs) -> Self {
        Self::from_parts(
            read_types(dirs).into_values(),
            read_apps(dirs).into_values(),
        )
    }

    /// A catalog of what is given (for tests of the code that uses it).
    pub fn from_parts(
        types: impl IntoIterator<Item = MimeType>,
        apps: impl IntoIterator<Item = App>,
    ) -> Self {
        let mut catalog = Self {
            types: types.into_iter().map(|t| (t.name.clone(), t)).collect(),
            apps: apps.into_iter().map(|app| (app.id.clone(), app)).collect(),
        };
        for app in catalog.apps.values() {
            for mime in &app.mime_types {
                add(&mut catalog.types, mime, None);
            }
        }
        catalog
    }

    /// Every type, by name.
    pub fn types(&self) -> impl Iterator<Item = &MimeType> {
        self.types.values()
    }

    pub fn mime_type(&self, name: &str) -> Option<&MimeType> {
        self.types.get(name)
    }

    /// Every application, by id.
    pub fn apps(&self) -> impl Iterator<Item = &App> {
        self.apps.values()
    }

    pub fn app(&self, id: &str) -> Option<&App> {
        self.apps.get(id)
    }

    /// The applications whose desktop file says they open `mime`.
    pub fn apps_for<'a>(&'a self, mime: &'a str) -> impl Iterator<Item = &'a App> {
        self.apps
            .values()
            .filter(move |app| app.mime_types.iter().any(|m| m == mime))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testdir::TestDir;

    fn app(id: &str, types: &[&str]) -> App {
        App {
            id: id.to_owned(),
            name: id.to_owned(),
            no_display: false,
            mime_types: types.iter().map(|t| t.to_string()).collect(),
        }
    }

    #[test]
    fn from_parts_adds_the_types_the_apps_open() {
        let known = MimeType {
            name: "a/b".into(),
            globs: vec!["*.ab".into()],
        };
        let catalog = Catalog::from_parts([known.clone()], [app("x.desktop", &["a/b", "c/d"])]);
        let names: Vec<_> = catalog.types().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["a/b", "c/d"]);
        assert_eq!(catalog.mime_type("a/b"), Some(&known));
        assert!(catalog.mime_type("c/d").unwrap().globs.is_empty());
        assert!(catalog.mime_type("e/f").is_none());
    }

    #[test]
    fn finds_apps_by_id_and_by_type() {
        let catalog =
            Catalog::from_parts([], [app("x.desktop", &["a/b"]), app("y.desktop", &["c/d"])]);
        assert_eq!(catalog.apps().count(), 2);
        assert_eq!(catalog.app("x.desktop").unwrap().id, "x.desktop");
        assert!(catalog.app("z.desktop").is_none());
        let ids: Vec<_> = catalog.apps_for("c/d").map(|a| a.id.as_str()).collect();
        assert_eq!(ids, ["y.desktop"]);
        assert_eq!(catalog.apps_for("none/none").count(), 0);
    }

    #[test]
    fn load_reads_the_disk() {
        let dir = TestDir::new();
        dir.write("sys/mime/types", "text/html\n");
        dir.write(
            "sys/applications/x.desktop",
            "[Desktop Entry]\nName=X\nMimeType=text/html;x/y;\n",
        );
        let dirs = Dirs {
            config_home: dir.path().join("c"),
            config_dirs: vec![],
            data_home: dir.path().join("h"),
            data_dirs: vec![dir.path().join("sys")],
        };
        let catalog = Catalog::load(&dirs);
        assert_eq!(catalog.types().count(), 2);
        assert_eq!(catalog.app("x.desktop").unwrap().name, "X");
    }
}
