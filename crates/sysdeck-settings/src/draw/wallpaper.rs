//! The words of the rows of the wallpaper.

use rust_i18n::t;
use sysdeck_core::wallpaper::{Direction, Fit, Kind, Role, Shape, Theme, WallpaperSettings};

use crate::model::WallpaperRow;

pub(super) fn label(row: WallpaperRow) -> String {
    match row {
        WallpaperRow::Kind => t!("wallpaper_kind"),
        WallpaperRow::Preset => t!("wallpaper_preset"),
        WallpaperRow::Shape => t!("wallpaper_shape"),
        WallpaperRow::Direction => t!("wallpaper_direction"),
        WallpaperRow::Color(0) => t!("wallpaper_color_1"),
        WallpaperRow::Color(1) => t!("wallpaper_color_2"),
        WallpaperRow::Color(_) => t!("wallpaper_color_3"),
        WallpaperRow::Theme => t!("wallpaper_theme"),
        WallpaperRow::Fit => t!("wallpaper_fit"),
        WallpaperRow::Image => t!("wallpaper_image"),
    }
    .into_owned()
}

/// What a row is now. `typing` is what is being typed in the row of the picture, if it is.
pub(super) fn value(
    row: WallpaperRow,
    settings: &WallpaperSettings,
    typing: Option<&str>,
) -> String {
    match row {
        WallpaperRow::Kind => kind(settings.kind()),
        WallpaperRow::Preset => preset(settings),
        WallpaperRow::Shape => shape(settings.gradient().shape),
        WallpaperRow::Direction => direction(settings.gradient().direction),
        WallpaperRow::Color(slot) => settings.gradient().colors.get(slot).map_or_else(
            || t!("wallpaper_none").into_owned(),
            |role| role_name(*role),
        ),
        WallpaperRow::Theme => theme(settings.theme()),
        WallpaperRow::Fit => fit(settings.fit()),
        WallpaperRow::Image => image(settings, typing),
    }
}

fn image(settings: &WallpaperSettings, typing: Option<&str>) -> String {
    match (typing, settings.image.as_deref()) {
        (Some(text), _) => format!("{}\u{2581}", clean(text)),
        (None, Some(path)) => clean(path),
        (None, None) => t!("wallpaper_none").into_owned(),
    }
}

/// A path that came from a file: control characters are not drawn.
fn clean(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}

fn preset(settings: &WallpaperSettings) -> String {
    match settings.preset().map(|preset| preset.key) {
        Some("dusk") => t!("preset_dusk"),
        Some("ocean") => t!("preset_ocean"),
        Some("ember") => t!("preset_ember"),
        Some("meadow") => t!("preset_meadow"),
        Some("spotlight") => t!("preset_spotlight"),
        Some("mist") => t!("preset_mist"),
        _ => t!("preset_custom"),
    }
    .into_owned()
}

fn kind(kind: Kind) -> String {
    match kind {
        Kind::Profile => t!("kind_profile"),
        Kind::Gradient => t!("kind_gradient"),
        Kind::Theme => t!("kind_theme"),
        Kind::Image => t!("kind_image"),
    }
    .into_owned()
}

fn shape(shape: Shape) -> String {
    match shape {
        Shape::Linear => t!("shape_linear"),
        Shape::Radial => t!("shape_radial"),
    }
    .into_owned()
}

fn direction(direction: Direction) -> String {
    match direction {
        Direction::Vertical => t!("direction_vertical"),
        Direction::Horizontal => t!("direction_horizontal"),
        Direction::Diagonal => t!("direction_diagonal"),
    }
    .into_owned()
}

fn role_name(role: Role) -> String {
    match role {
        Role::Base => t!("role_base"),
        Role::Surface => t!("role_surface"),
        Role::Text => t!("role_text"),
        Role::Accent => t!("role_accent"),
        Role::Muted => t!("role_muted"),
        Role::Good => t!("role_good"),
        Role::Warn => t!("role_warn"),
        Role::Bad => t!("role_bad"),
    }
    .into_owned()
}

fn theme(theme: Theme) -> String {
    match theme {
        Theme::Aurora => t!("theme_aurora"),
        Theme::Horizon => t!("theme_horizon"),
        Theme::Grid => t!("theme_grid"),
        Theme::Rings => t!("theme_rings"),
        Theme::Stripes => t!("theme_stripes"),
    }
    .into_owned()
}

fn fit(fit: Fit) -> String {
    match fit {
        Fit::Fill => t!("fit_fill"),
        Fit::Fit => t!("fit_fit"),
        Fit::Stretch => t!("fit_stretch"),
        Fit::Center => t!("fit_center"),
        Fit::Tile => t!("fit_tile"),
    }
    .into_owned()
}
