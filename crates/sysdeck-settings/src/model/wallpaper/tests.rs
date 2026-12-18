use sysdeck_core::wallpaper::PRESETS;

use super::*;

fn after(row: WallpaperRow, config: &mut Config) {
    row.next(&config.wallpaper).unwrap().apply(config);
}

#[test]
fn the_kind_goes_round_and_shows_what_it_says() {
    let mut config = Config::default();
    let mut seen = Vec::new();
    for _ in 0..4 {
        after(WallpaperRow::Kind, &mut config);
        seen.push(config.wallpaper.kind());
    }
    assert_eq!(
        seen,
        [Kind::Gradient, Kind::Theme, Kind::Image, Kind::Profile]
    );
}

#[test]
fn the_preset_sets_the_whole_gradient_and_shows_it() {
    let mut config = Config::default();
    after(WallpaperRow::Preset, &mut config);
    let preset = &PRESETS[1];
    assert_eq!(config.wallpaper.preset(), Some(preset));
    assert_eq!(config.wallpaper.kind(), Kind::Gradient);
    assert_eq!(config.wallpaper.shape.as_deref(), Some(preset.shape.key()));
    assert_eq!(
        config.wallpaper.direction.as_deref(),
        Some(preset.direction.key())
    );
    for _ in 0..PRESETS.len() - 1 {
        after(WallpaperRow::Preset, &mut config);
    }
    assert_eq!(config.wallpaper.preset(), Some(&PRESETS[0]));
}

#[test]
fn the_shape_the_direction_and_each_color_change_only_their_own_and_show_the_gradient() {
    let mut config = Config::default();
    after(WallpaperRow::Shape, &mut config);
    assert_eq!(config.wallpaper.gradient().shape, Shape::Radial);
    assert_eq!(config.wallpaper.kind(), Kind::Gradient);
    assert_eq!(config.wallpaper.direction, None);
    assert_eq!(config.wallpaper.colors, None);

    let mut config = Config::default();
    after(WallpaperRow::Direction, &mut config);
    assert_eq!(config.wallpaper.gradient().direction, Direction::Horizontal);
    assert_eq!(config.wallpaper.shape, None);

    let mut config = Config::default();
    after(WallpaperRow::Color(0), &mut config);
    assert_eq!(
        config.wallpaper.gradient().colors,
        [Role::Surface, Role::Surface, Role::Accent]
    );
    after(WallpaperRow::Color(2), &mut config);
    assert_eq!(
        config.wallpaper.gradient().colors,
        [Role::Surface, Role::Surface, Role::Muted]
    );
    assert_eq!(config.wallpaper.shape, None);
}

#[test]
fn the_third_color_goes_round_through_none_and_back() {
    let mut config = Config::default();
    config.wallpaper.colors = Some(vec!["base".into(), "accent".into(), "bad".into()]);
    after(WallpaperRow::Color(2), &mut config);
    assert_eq!(config.wallpaper.gradient().colors.len(), 2);
    after(WallpaperRow::Color(2), &mut config);
    assert_eq!(
        config.wallpaper.gradient().colors,
        [Role::Base, Role::Accent, Role::Base]
    );
}

#[test]
fn the_theme_shows_a_theme_and_the_way_a_picture_is_put_shows_nothing_else() {
    let mut config = Config::default();
    after(WallpaperRow::Theme, &mut config);
    assert_eq!(config.wallpaper.theme(), Theme::Horizon);
    assert_eq!(config.wallpaper.kind(), Kind::Theme);
    let mut config = Config::default();
    after(WallpaperRow::Fit, &mut config);
    assert_eq!(config.wallpaper.fit(), Fit::Fit);
    assert_eq!(config.wallpaper.kind, None);
}

#[test]
fn the_picture_is_typed_and_has_no_next() {
    assert_eq!(
        WallpaperRow::Image.next(&WallpaperSettings::default()),
        None
    );
    for row in WallpaperRow::ALL {
        assert_eq!(
            row.next(&WallpaperSettings::default()).is_none(),
            row == WallpaperRow::Image
        );
    }
}

#[test]
fn a_typed_path_is_kept_trimmed_and_shows_the_picture() {
    let change = WallpaperChange::image("  /home/me/a.png \n").unwrap();
    assert_eq!(
        change,
        WallpaperChange::Image(Some("/home/me/a.png".into()))
    );
    let mut config = Config::default();
    change.apply(&mut config);
    assert_eq!(config.wallpaper.kind(), Kind::Image);
    assert_eq!(config.wallpaper.image.as_deref(), Some("/home/me/a.png"));
}

#[test]
fn nothing_typed_forgets_the_picture_and_what_is_not_a_path_is_refused() {
    let mut config = Config::default();
    WallpaperChange::image("/a.png").unwrap().apply(&mut config);
    let forget = WallpaperChange::image("   ").unwrap();
    assert_eq!(forget, WallpaperChange::Image(None));
    forget.apply(&mut config);
    assert_eq!(config.wallpaper.image, None);
    assert_eq!(config.wallpaper.kind(), Kind::Image);
    for bad in ["a.png", "~/a.png", "/a/../b", "/a/", "/a\u{1b}b"] {
        assert_eq!(WallpaperChange::image(bad), Err(NotAPath), "{bad:?}");
    }
}
