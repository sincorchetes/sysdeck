//! Asking for a package file to be installed. The files panel installs nothing: it hands the
//! path to the shell, which takes it to the packages panel.

use rust_i18n::t;

use super::FilesPanel;
use crate::model::Kind;

/// The endings of package files; whether this system takes one is not for here to say.
const PACKAGES: [&str; 4] = [".deb", ".rpm", ".pkg.tar.zst", ".pkg.tar.xz"];

impl FilesPanel {
    pub(super) fn ask_install(&mut self) {
        // A name that was cleaned to be shown must never reach another file.
        let package = self.current().filter(|e| {
            e.exact
                && !matches!(e.kind, Kind::Dir | Kind::Other)
                && PACKAGES.iter().any(|end| e.name.ends_with(end))
        });
        let path = package.and_then(|e| self.folder.join(&e.name).to_str().map(str::to_owned));
        if path.is_none() {
            self.notice = Some(t!("not_a_package").into_owned());
        }
        self.package = path;
    }
}
