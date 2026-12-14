//! The pictures an item says: a list of pixmaps and, failing that, the name of an icon of the
//! themes. The icon, the icon that asks for attention, its overlay and the one of the tooltip
//! are all said that way.

use std::path::PathBuf;

use crate::image::Image;
use crate::item::Properties;
use crate::theme;

/// The most pixmaps looked at in one icon.
const MOST_PIXMAPS: usize = 16;

/// The pixmap nearest to `want` pixels that is not smaller, or else the largest there is.
pub fn best(list: &[(i32, i32, Vec<u8>)], want: u32) -> Option<Image> {
    let mut images: Vec<Image> = list
        .iter()
        .take(MOST_PIXMAPS)
        .filter_map(|(w, h, data)| Image::from_pixmap(*w, *h, data))
        .collect();
    images.sort_by_key(|i| (i.width < want, i.width.abs_diff(want)));
    images.into_iter().next()
}

/// The picture of a property that holds pixmaps (`IconPixmap`), or else of the icon named by
/// another (`IconName`) in the roots of the themes.
pub fn of(
    properties: &Properties,
    pixmaps: &str,
    name: &str,
    roots: &[PathBuf],
    want: u32,
) -> Option<Image> {
    let list = properties
        .get(pixmaps)
        .and_then(|v| Vec::<(i32, i32, Vec<u8>)>::try_from(v.try_clone().ok()?).ok());
    if let Some(image) = list.and_then(|list| best(&list, want)) {
        return Some(image);
    }
    let name = properties
        .get(name)
        .and_then(|v| String::try_from(v.try_clone().ok()?).ok())?;
    theme::load(&name, roots, want)
}
