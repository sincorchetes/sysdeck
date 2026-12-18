//! The rows of the wallpaper, and how each one changes the configuration.

use sysdeck_core::config::Config;
use sysdeck_core::wallpaper::{
    Direction, Fit, Kind, Preset, Role, Shape, Theme, WallpaperSettings, valid_image_path,
};

/// A line of the wallpaper.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WallpaperRow {
    Kind,
    Preset,
    Shape,
    Direction,
    /// The first, second or third color of the gradient.
    Color(usize),
    Theme,
    Fit,
    /// The path of the picture, which is typed.
    Image,
}

impl WallpaperRow {
    pub const ALL: [Self; 10] = [
        Self::Kind,
        Self::Preset,
        Self::Shape,
        Self::Direction,
        Self::Color(0),
        Self::Color(1),
        Self::Color(2),
        Self::Theme,
        Self::Fit,
        Self::Image,
    ];

    /// What choosing the row again does. The picture is typed, so it has no next.
    pub fn next(self, settings: &WallpaperSettings) -> Option<WallpaperChange> {
        Some(match self {
            Self::Kind => WallpaperChange::Kind(settings.kind().next()),
            Self::Preset => WallpaperChange::Preset(settings.next_preset()),
            Self::Shape => WallpaperChange::Shape(settings.gradient().shape.next()),
            Self::Direction => WallpaperChange::Direction(settings.gradient().direction.next()),
            Self::Color(slot) => WallpaperChange::Colors(settings.next_colors(slot)),
            Self::Theme => WallpaperChange::Theme(settings.theme().next()),
            Self::Fit => WallpaperChange::Fit(settings.fit().next()),
            Self::Image => return None,
        })
    }
}

/// What was typed is not the path of a picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotAPath;

/// One change of the wallpaper.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WallpaperChange {
    Kind(Kind),
    Preset(&'static Preset),
    Shape(Shape),
    Direction(Direction),
    Colors(Vec<Role>),
    Theme(Theme),
    Fit(Fit),
    /// The path of the picture, or none to forget it.
    Image(Option<String>),
}

impl WallpaperChange {
    /// The change that a typed path makes: nothing typed forgets the picture, and what cannot be
    /// the path of a file is refused.
    pub fn image(typed: &str) -> Result<Self, NotAPath> {
        let path = typed.trim();
        if path.is_empty() {
            Ok(Self::Image(None))
        } else if valid_image_path(path) {
            Ok(Self::Image(Some(path.to_owned())))
        } else {
            Err(NotAPath)
        }
    }

    /// Changing what a kind is made of shows that kind, so that the change is seen.
    pub fn apply(&self, config: &mut Config) {
        let wallpaper = &mut config.wallpaper;
        let mut show = |kind: Kind| wallpaper.kind = Some(kind.key().to_owned());
        match self {
            Self::Kind(kind) => show(*kind),
            Self::Preset(_) | Self::Shape(_) | Self::Direction(_) | Self::Colors(_) => {
                show(Kind::Gradient);
            }
            Self::Theme(_) => show(Kind::Theme),
            Self::Image(Some(_)) => show(Kind::Image),
            Self::Image(None) | Self::Fit(_) => {}
        }
        match self {
            Self::Kind(_) => {}
            Self::Preset(preset) => {
                wallpaper.shape = Some(preset.shape.key().to_owned());
                wallpaper.direction = Some(preset.direction.key().to_owned());
                wallpaper.colors = Some(keys(preset.colors));
            }
            Self::Shape(shape) => wallpaper.shape = Some(shape.key().to_owned()),
            Self::Direction(direction) => wallpaper.direction = Some(direction.key().to_owned()),
            Self::Colors(colors) => wallpaper.colors = Some(keys(colors)),
            Self::Theme(theme) => wallpaper.theme = Some(theme.key().to_owned()),
            Self::Fit(fit) => wallpaper.fit = Some(fit.key().to_owned()),
            Self::Image(path) => wallpaper.image.clone_from(path),
        }
    }
}

fn keys(roles: &[Role]) -> Vec<String> {
    roles.iter().map(|role| role.key().to_owned()).collect()
}

#[cfg(test)]
mod tests;
