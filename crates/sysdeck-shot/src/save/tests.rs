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
