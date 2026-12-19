//! The font of our own (`tools/icon-font`) must draw every icon the code asks for.

use std::{collections::BTreeSet, fs, path::Path};

use cosmic_text::{FontSystem, fontdb};

const FONT: &[u8] = include_bytes!("../../../data/fonts/sysdeck-icons.ttf");
/// The private-use area, without its last code point: tests of the sanitizer of `sysdeck-ipp` write
/// `U+F8FF` on purpose, as the edge of what is not text, and it is no icon.
const PRIVATE_USE: std::ops::RangeInclusive<u32> = 0xE000..=0xF8FE;

fn rust_files(folder: &Path, found: &mut Vec<std::path::PathBuf>) {
    for entry in fs::read_dir(folder).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, found);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            found.push(path);
        }
    }
}

/// The private-use characters written as `\u{...}` anywhere in the crates.
fn icons_in_code() -> BTreeSet<u32> {
    let mut files = Vec::new();
    rust_files(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join(".."),
        &mut files,
    );
    let mut icons = BTreeSet::new();
    for file in files {
        let text = fs::read_to_string(file).unwrap();
        for piece in text.split("\\u{").skip(1) {
            let digits = piece.split('}').next().unwrap_or_default();
            if let Ok(code) = u32::from_str_radix(digits, 16)
                && PRIVATE_USE.contains(&code)
            {
                icons.insert(code);
            }
        }
    }
    icons
}

fn drawn_by_the_font() -> BTreeSet<u32> {
    let mut database = fontdb::Database::new();
    database.load_font_data(FONT.to_vec());
    let id = database.faces().next().expect("the font has a face").id;
    let mut system = FontSystem::new_with_locale_and_db("en-US".to_owned(), database);
    let font = system
        .get_font(id, cosmic_text::Weight::NORMAL)
        .expect("the font loads");
    PRIVATE_USE
        .filter(|code| char::from_u32(*code).is_some_and(|c| font.as_swash().charmap().map(c) != 0))
        .collect()
}

#[test]
fn every_icon_the_code_uses_is_in_the_font() {
    let used = icons_in_code();
    assert!(
        used.len() > 20,
        "the scan of the code found only {}",
        used.len()
    );
    let drawn = drawn_by_the_font();
    let missing: Vec<String> = used
        .difference(&drawn)
        .map(|c| format!("{c:04X}"))
        .collect();
    assert!(missing.is_empty(), "icons without a drawing: {missing:?}");
}

#[test]
fn the_font_has_no_icon_nobody_uses() {
    let unused: Vec<String> = drawn_by_the_font()
        .difference(&icons_in_code())
        .map(|c| format!("{c:04X}"))
        .collect();
    assert!(unused.is_empty(), "drawn but not used: {unused:?}");
}
