use super::*;

fn read(text: &str) -> WallpaperSettings {
    toml::from_str::<crate::config::Config>(text)
        .unwrap()
        .wallpaper
        .sanitized()
}

fn keys(list: &[&str]) -> Option<Vec<String>> {
    Some(list.iter().map(|k| (*k).to_owned()).collect())
}

#[test]
fn nothing_chosen_is_the_color_of_the_profile() {
    let unset = WallpaperSettings::default();
    assert!(unset.is_unset());
    assert_eq!(unset.kind(), Kind::Profile);
    assert_eq!(unset.fit(), Fit::Fill);
    assert_eq!(unset.theme(), Theme::Aurora);
    assert_eq!(unset.image_path(), None);
    assert!(!read("[wallpaper]\nkind = \"image\"\n").is_unset());
}

#[test]
fn every_list_goes_round_and_is_known_by_its_keys() {
    fn round<T: Copy + PartialEq + std::fmt::Debug>(
        all: &[T],
        key: fn(T) -> &'static str,
        from: fn(&str) -> Option<T>,
        next: fn(T) -> T,
    ) {
        for (at, one) in all.iter().enumerate() {
            assert_eq!(from(key(*one)), Some(*one));
            assert_eq!(next(*one), all[(at + 1) % all.len()]);
        }
        assert_eq!(from("nothing"), None);
        assert_eq!(from(""), None);
    }
    round(Kind::ALL, Kind::key, Kind::from_key, Kind::next);
    round(Shape::ALL, Shape::key, Shape::from_key, Shape::next);
    round(
        Direction::ALL,
        Direction::key,
        Direction::from_key,
        Direction::next,
    );
    round(Role::ALL, Role::key, Role::from_key, Role::next);
    round(Theme::ALL, Theme::key, Theme::from_key, Theme::next);
    round(Fit::ALL, Fit::key, Fit::from_key, Fit::next);
    assert_eq!(
        (Kind::ALL.len(), Shape::ALL.len(), Direction::ALL.len()),
        (4, 2, 3)
    );
    assert_eq!(
        (Role::ALL.len(), Theme::ALL.len(), Fit::ALL.len()),
        (8, 5, 5)
    );
}

#[test]
fn a_wrong_key_is_dropped_and_does_not_cost_the_others() {
    let kept = read(
        "[wallpaper]\nkind = \"video\"\nshape = \"radial\"\ndirection = \"up\"\ntheme = \"rings\"\nfit = \"tile\"\n",
    );
    assert_eq!(kept.kind, None);
    assert_eq!(kept.shape.as_deref(), Some("radial"));
    assert_eq!(kept.direction, None);
    assert_eq!(kept.theme(), Theme::Rings);
    assert_eq!(kept.fit(), Fit::Tile);
}

#[test]
fn the_path_of_an_image_is_absolute_bounded_and_clean() {
    assert!(valid_image_path("/home/me/Pictures/a.png"));
    assert!(valid_image_path("/a"));
    for bad in [
        "",
        "/",
        "relative.png",
        "~/a.png",
        "/a/../b.png",
        "/a/..",
        "/dir/",
        "/a\nb.png",
        "/a\0b.png",
        "/a\x1b[0m.png",
    ] {
        assert!(!valid_image_path(bad), "{bad:?}");
    }
    let longest = format!("/{}", "a".repeat(MAX_IMAGE_PATH - 1));
    assert!(valid_image_path(&longest));
    assert!(!valid_image_path(&format!("{longest}a")));
    assert!(valid_image_path("/a/..b/c...png"));
}

#[test]
fn a_path_that_cannot_be_right_is_dropped_from_the_table() {
    let with = |path: &str| read(&format!("[wallpaper]\nimage = {path:?}\n"));
    assert_eq!(with("/p/a.jpg").image_path(), Some(Path::new("/p/a.jpg")));
    assert_eq!(with("p/a.jpg").image, None);
    assert_eq!(with("/p/../a.jpg").image, None);
    assert!(with("/p/../a.jpg").is_unset());
}

#[test]
fn the_colors_are_two_or_three_known_roles() {
    let with = |list: &[&str]| {
        WallpaperSettings {
            colors: keys(list),
            ..WallpaperSettings::default()
        }
        .sanitized()
        .colors
    };
    assert_eq!(with(&["base"]), None);
    assert_eq!(with(&[]), None);
    assert_eq!(with(&["base", "accent", "text", "bad"]), None);
    assert_eq!(with(&["base", "pink"]), None);
    assert_eq!(with(&["base", "accent"]), keys(&["base", "accent"]));
    assert_eq!(
        with(&["bad", "good", "warn"]),
        keys(&["bad", "good", "warn"])
    );
}

#[test]
fn what_is_not_chosen_of_a_gradient_is_what_the_first_preset_has() {
    let none = WallpaperSettings::default().gradient();
    assert_eq!(none.shape, PRESETS[0].shape);
    assert_eq!(none.direction, PRESETS[0].direction);
    assert_eq!(none.colors, PRESETS[0].colors);
    let radial = WallpaperSettings {
        shape: Some("radial".into()),
        colors: keys(&["good", "text"]),
        ..WallpaperSettings::default()
    }
    .gradient();
    assert_eq!(radial.shape, Shape::Radial);
    assert_eq!(radial.direction, Direction::Vertical);
    assert_eq!(radial.colors, [Role::Good, Role::Text]);
}

#[test]
fn a_color_goes_to_the_next_role_and_the_third_may_go_away() {
    let at = |colors: &[&str]| WallpaperSettings {
        colors: keys(colors),
        ..WallpaperSettings::default()
    };
    let two = at(&["base", "bad"]);
    assert_eq!(two.next_colors(0), [Role::Surface, Role::Bad]);
    assert_eq!(two.next_colors(1), [Role::Base, Role::Base]);
    assert_eq!(two.next_colors(2), [Role::Base, Role::Bad, Role::Base]);
    assert_eq!(two.next_colors(3), [Role::Base, Role::Bad]);
    let three = at(&["base", "bad", "warn"]);
    assert_eq!(three.next_colors(2), [Role::Base, Role::Bad, Role::Bad]);
    assert_eq!(
        at(&["base", "bad", "bad"]).next_colors(2),
        [Role::Base, Role::Bad]
    );
    assert_eq!(
        WallpaperSettings::default().next_colors(1),
        [Role::Base, Role::Text, Role::Accent]
    );
}

#[test]
fn the_presets_go_round_and_one_that_was_changed_is_none() {
    assert_eq!(WallpaperSettings::default().preset(), Some(&PRESETS[0]));
    let mut settings = WallpaperSettings::default();
    for (at, preset) in PRESETS.iter().enumerate() {
        assert_eq!(settings.preset(), Some(preset));
        let next = settings.next_preset();
        assert_eq!(next, &PRESETS[(at + 1) % PRESETS.len()]);
        settings = WallpaperSettings {
            shape: Some(next.shape.key().into()),
            direction: Some(next.direction.key().into()),
            colors: Some(next.colors.iter().map(|r| r.key().into()).collect()),
            ..WallpaperSettings::default()
        };
    }
    let changed = WallpaperSettings {
        colors: keys(&["text", "text"]),
        ..WallpaperSettings::default()
    };
    assert_eq!(changed.preset(), None);
    assert_eq!(changed.next_preset(), &PRESETS[0]);
}

#[test]
fn every_preset_has_a_name_and_two_or_three_colors_and_none_is_repeated() {
    for (at, preset) in PRESETS.iter().enumerate() {
        assert!((LEAST_COLORS..=MOST_COLORS).contains(&preset.colors.len()));
        assert!(preset.key.chars().all(|c| c.is_ascii_lowercase()));
        assert!(PRESETS[..at].iter().all(|other| other.key != preset.key));
        assert!(PRESETS[..at].iter().all(|other| other != preset));
    }
}

#[test]
fn the_table_goes_to_the_file_and_back_without_what_is_not_chosen() {
    let settings = WallpaperSettings {
        kind: Some("image".into()),
        image: Some("/p/a.png".into()),
        fit: Some("center".into()),
        ..WallpaperSettings::default()
    };
    let text = toml::to_string(&settings).unwrap();
    assert_eq!(
        text,
        "kind = \"image\"\nimage = \"/p/a.png\"\nfit = \"center\"\n"
    );
    assert_eq!(
        toml::from_str::<WallpaperSettings>(&text).unwrap(),
        settings
    );
}
