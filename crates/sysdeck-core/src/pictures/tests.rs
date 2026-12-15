use std::os::unix::fs::PermissionsExt;

use super::*;

fn home() -> PathBuf {
    PathBuf::from("/home/u")
}

#[test]
fn the_folder_of_pictures_is_the_one_the_user_has() {
    let named = |text: &str| pictures(text, &home());
    assert_eq!(
        named("# c\nXDG_PICTURES_DIR=\"$HOME/Imágenes\"\n"),
        home().join("Imágenes")
    );
    assert_eq!(
        named("XDG_PICTURES_DIR=\"/data/pics\""),
        PathBuf::from("/data/pics")
    );
    let usual = home().join("Pictures");
    for text in [
        "",
        "XDG_PICTURES_DIR=\"relative\"",
        "XDG_PICTURES_DIR=/no/quotes",
        "XDG_PICTURES_DIR=\"$HOME/\"",
        "XDG_MUSIC_DIR=\"/m\"",
    ] {
        assert_eq!(named(text), usual, "{text}");
    }
}

struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        // Writable again first, in case the test stopped while it was not.
        let inside = self.0.join("Screenshots");
        let _ = fs::set_permissions(inside, fs::Permissions::from_mode(0o700));
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn it_is_saved_only_for_its_owner_and_never_over_another() {
    let name = format!("sysdeck-shot-test-{}", std::process::id());
    let folder = Folder(std::env::temp_dir().join(name));
    let inside = folder.0.join("Screenshots");

    let first = save(&inside, "now", b"one").unwrap();
    let second = save(&inside, "now", b"two").unwrap();

    assert_eq!(first, inside.join("screenshot-now.png"));
    assert_eq!(second, inside.join("screenshot-now-1.png"));
    assert_eq!(fs::read(&first).unwrap(), b"one");
    assert_eq!(fs::read(&second).unwrap(), b"two");
    let mode = fs::metadata(&first).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    assert!(save(&first, "now", b"x").is_err(), "a file is no folder");

    // A folder that cannot be written is said at once, not tried over and over.
    fs::set_permissions(&inside, fs::Permissions::from_mode(0o500)).unwrap();
    let refused = save(&inside, "later", b"x").unwrap_err().to_string();
    assert!(!refused.contains("too many"), "{refused}");
    fs::set_permissions(&inside, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(MOST, 16_384);
}

#[test]
fn the_folder_is_found_from_the_configuration_of_the_user_or_the_usual_one() {
    let base = std::env::temp_dir().join(format!("sysdeck-pictures-test-{}", std::process::id()));
    let _clean = Folder(base.clone());
    let config = base.join("config");
    fs::create_dir_all(&config).unwrap();
    fs::write(
        config.join("user-dirs.dirs"),
        "XDG_PICTURES_DIR=\"$HOME/Fotos\"\n",
    )
    .unwrap();

    let named = folder_in("Capturas", &base, Some(&config));
    assert_eq!(named, base.join("Fotos").join("Capturas"));
    // With no configuration there, the usual folder.
    let usual = folder_in("Capturas", &base, Some(&base.join("nowhere")));
    assert_eq!(usual, base.join("Pictures").join("Capturas"));
    // With none said, it is looked for under `.config` of the home.
    fs::create_dir_all(base.join(".config")).unwrap();
    fs::write(
        base.join(".config/user-dirs.dirs"),
        "XDG_PICTURES_DIR=\"/data/pics\"\n",
    )
    .unwrap();
    assert_eq!(folder_in("x", &base, None), PathBuf::from("/data/pics/x"));
}

#[test]
fn the_stamp_is_a_date_and_a_time_that_make_a_name() {
    let stamp = stamp();
    let shape: Vec<char> = stamp
        .chars()
        .map(|c| if c.is_ascii_digit() { '9' } else { c })
        .collect();
    assert_eq!(
        shape.iter().collect::<String>(),
        "9999-99-99_99-99-99",
        "{stamp}"
    );
}
