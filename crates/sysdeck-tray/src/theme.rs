//! Finds the file of an icon that an app names, in the icon themes of the system. PNG files
//! and SVG drawings are used. The name is untrusted: it is a name, or the absolute path of a file.

use std::path::{Path, PathBuf};

use crate::image::Image;

/// The themes tried, in this order: the fallback of every theme, then a common one.
const THEMES: [&str; 2] = ["hicolor", "Adwaita"];
/// Where the files of an icon are kept in a theme.
const KINDS: [&str; 6] = [
    "apps",
    "status",
    "devices",
    "panel",
    "categories",
    "mimetypes",
];
/// The most folders of sizes looked at in a theme.
const MOST_SIZES: usize = 64;
const MOST_NAME: usize = 128;

/// Where the icons are: the folder the app gave, then those of the user and the system.
pub fn roots(extra: Option<&str>, home: Option<&Path>, data_dirs: &str) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    roots.extend(extra.filter(|e| e.starts_with('/')).map(PathBuf::from));
    roots.extend(home.map(|h| h.join(".local/share/icons")));
    let dirs = data_dirs.split(':').filter(|d| d.starts_with('/'));
    roots.extend(dirs.clone().map(|d| Path::new(d).join("icons")));
    roots.extend(dirs.map(|d| Path::new(d).join("pixmaps")));
    roots
}

/// The picture of the icon named `name`, as near `want` pixels as the theme has.
pub fn load(name: &str, roots: &[PathBuf], want: u32) -> Option<Image> {
    if name.starts_with('/') {
        return open(Path::new(name));
    }
    if name.is_empty() || name.len() > MOST_NAME || name.contains(['/', '\\']) || name == ".." {
        return None;
    }
    roots
        .iter()
        .flat_map(|root| file_in(root, name, want))
        .find_map(|file| open(&file))
}

/// Reads a file of an icon: an SVG if it says so, else a PNG.
fn open(file: &Path) -> Option<Image> {
    if file
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("svg"))
    {
        Image::from_svg(file)
    } else {
        Image::from_png(file)
    }
}

/// The files of the icon in a root: loose in it, or in the themes of it.
fn file_in(root: &Path, name: &str, want: u32) -> Vec<PathBuf> {
    let file = format!("{name}.png");
    let mut found = vec![root.join(&file)];
    for theme in THEMES {
        for size in sizes(&root.join(theme), want) {
            found.extend(KINDS.map(|kind| root.join(theme).join(&size).join(kind).join(&file)));
        }
    }
    // The drawings that have no size come after the pictures that have one.
    let vector = format!("{name}.svg");
    found.push(root.join(&vector));
    for theme in THEMES {
        found.extend(KINDS.map(|kind| root.join(theme).join("scalable").join(kind).join(&vector)));
    }
    found.retain(|file| file.is_file());
    found
}

/// The folders of sizes of a theme (`48x48`), the nearest to `want` first and the first of
/// them not smaller if there is one.
fn sizes(theme: &Path, want: u32) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(theme) else {
        return Vec::new();
    };
    let mut sizes: Vec<(u32, String)> = entries
        .flatten()
        .take(MOST_SIZES)
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let (side, _) = name.split_once('x')?;
            Some((side.parse().ok()?, name))
        })
        .collect();
    sizes.sort_by_key(|(side, _)| (*side < want, side.abs_diff(want)));
    sizes.into_iter().map(|(_, name)| name).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("sysdeck-tray-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    fn icon(path: &Path) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut encoder = png::Encoder::new(std::fs::File::create(path).unwrap(), 1, 1);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&[1, 2, 3, 255]).unwrap();
    }

    #[test]
    fn the_nearest_size_not_smaller_comes_first() {
        let theme = folder("sizes");
        for side in ["16x16", "24x24", "48x48", "scalable", "x"] {
            std::fs::create_dir_all(theme.join(side)).unwrap();
        }
        assert_eq!(sizes(&theme, 22), ["24x24", "48x48", "16x16"]);
        assert_eq!(sizes(&theme, 64), ["48x48", "24x24", "16x16"]);
        std::fs::remove_dir_all(&theme).unwrap();
    }

    #[test]
    fn an_icon_is_found_in_a_theme_of_a_root() {
        let root = folder("root");
        icon(&root.join("hicolor/48x48/apps/app.png"));
        let image = load("app", std::slice::from_ref(&root), 22).unwrap();
        assert_eq!(image.pixels, [3, 2, 1, 255]);
        assert_eq!(load("other", std::slice::from_ref(&root), 22), None);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_name_that_climbs_out_of_the_root_is_refused() {
        let root = folder("climb");
        icon(&root.join("secret.png"));
        let roots = [root.join("hicolor")];
        assert_eq!(load("../secret", &roots, 22), None);
        assert_eq!(load("a/../../secret", &roots, 22), None);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_path_is_used_as_it_is() {
        let root = folder("path");
        icon(&root.join("one.png"));
        let name = root.join("one.png").display().to_string();
        assert!(load(&name, &[], 22).is_some());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_drawing_without_size_is_found_after_the_pictures_of_a_size() {
        let root = folder("scalable");
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><rect width="16" height="16" fill="#0000ff"/></svg>"##;
        std::fs::create_dir_all(root.join("hicolor/scalable/apps")).unwrap();
        std::fs::write(root.join("hicolor/scalable/apps/vector.svg"), svg).unwrap();
        std::fs::write(root.join("loose.svg"), svg).unwrap();
        let roots = std::slice::from_ref(&root);
        assert_eq!(
            load("vector", roots, 22).unwrap().pixels[..4],
            [255, 0, 0, 255]
        );
        assert!(load("loose", roots, 22).is_some());
        // A picture of a size wins over the drawing.
        icon(&root.join("hicolor/48x48/apps/vector.png"));
        assert_eq!(load("vector", roots, 22).unwrap().width, 1);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn the_roots_start_with_what_the_app_gave() {
        let roots = roots(
            Some("/app/icons"),
            Some(Path::new("/home/u")),
            "/usr/share:rel:/b",
        );
        assert_eq!(
            roots,
            [
                PathBuf::from("/app/icons"),
                PathBuf::from("/home/u/.local/share/icons"),
                PathBuf::from("/usr/share/icons"),
                PathBuf::from("/b/icons"),
                PathBuf::from("/usr/share/pixmaps"),
                PathBuf::from("/b/pixmaps"),
            ]
        );
    }
}
