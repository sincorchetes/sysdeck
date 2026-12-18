use crate::limits::MAX_NAME;

/// `type/subtype` of ASCII letters, digits and `+-._`, at most 255 bytes.
pub fn valid_mime_type(name: &str) -> bool {
    let Some((kind, subtype)) = name.split_once('/') else {
        return false;
    };
    name.len() <= MAX_NAME && part(kind) && part(subtype)
}

fn part(text: &str) -> bool {
    text.starts_with(|c: char| c.is_ascii_alphanumeric())
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"+-._".contains(&b))
}

/// ASCII `[A-Za-z0-9._+@:~-]` ending in `.desktop`, at most 255 bytes.
pub fn valid_desktop_id(id: &str) -> bool {
    id.len() <= MAX_NAME
        && id.len() > ".desktop".len()
        && id.ends_with(".desktop")
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._+@:~-".contains(&b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mime_types() {
        for good in ["text/html", "x-scheme-handler/http", "image/svg+xml", "a/b"] {
            assert!(valid_mime_type(good), "{good}");
        }
        let long = format!("a/{}", "b".repeat(254));
        let longest = format!("a/{}", "b".repeat(253));
        assert!(!valid_mime_type(&long));
        assert!(valid_mime_type(&longest));
        for bad in [
            "", "text", "text/", "/html", "a/b/c", "a/b;c", "a/b=c", "a b/c", "a/b\n", "a/é",
            "../x", "a/..", ".a/b", "a/-b",
        ] {
            assert!(!valid_mime_type(bad), "{bad:?}");
        }
    }

    #[test]
    fn desktop_ids() {
        for good in [
            "a.desktop",
            "org.gnome.Nautilus.desktop",
            "kde4-konsole.desktop",
            "x@y:z~.desktop",
        ] {
            assert!(valid_desktop_id(good), "{good}");
        }
        let longest = format!("{}.desktop", "a".repeat(247));
        let long = format!("{}.desktop", "a".repeat(248));
        assert!(valid_desktop_id(&longest));
        assert!(!valid_desktop_id(&long));
        for bad in [
            ".desktop",
            "a",
            "a.desktopx",
            "a;b.desktop",
            "a b.desktop",
            "a/b.desktop",
            "a=b.desktop",
            "a\nb.desktop",
            "é.desktop",
        ] {
            assert!(!valid_desktop_id(bad), "{bad:?}");
        }
    }
}
