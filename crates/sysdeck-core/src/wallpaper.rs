//! The desktop background the user chose, kept in `config.toml` (`[wallpaper]`) and followed by
//! `sysdeck-wallpaper`. The table is untrusted: what is not one of the known keys, and an image
//! path that cannot be right, is dropped. See `docs/design/wallpaper.md`.

use std::path::Path;

use serde::{Deserialize, Serialize};

mod choice;
mod presets;

pub use choice::{Direction, Fit, Kind, Role, Shape, Theme};
pub use presets::{PRESETS, Preset};

/// The longest path of an image that is accepted, in bytes: `PATH_MAX` of Linux.
pub const MAX_IMAGE_PATH: usize = 4096;
/// A gradient has two or three colors.
pub const LEAST_COLORS: usize = 2;
pub const MOST_COLORS: usize = 3;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WallpaperSettings {
    /// What the background is, by the key of a [`Kind`]. Nothing chosen: the color of the profile.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// How the gradient spreads, by the key of a [`Shape`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shape: Option<String>,
    /// Where a linear gradient goes, by the key of a [`Direction`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub direction: Option<String>,
    /// The two or three colors of the gradient, by the keys of a [`Role`] of the profile.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub colors: Option<Vec<String>>,
    /// The background that we draw, by the key of a [`Theme`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub theme: Option<String>,
    /// The picture: the absolute path of a PNG or JPEG file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    /// How the picture is put on the screen, by the key of a [`Fit`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fit: Option<String>,
}

/// A gradient, with everything it needs to be drawn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gradient {
    pub shape: Shape,
    pub direction: Direction,
    /// Two or three.
    pub colors: Vec<Role>,
}

/// Whether `path` can be the path of an image: absolute, not longer than [`MAX_IMAGE_PATH`], with
/// no control character and no `..`. That it is a regular file is for whoever opens it to check.
pub fn valid_image_path(path: &str) -> bool {
    path.len() <= MAX_IMAGE_PATH
        && path.starts_with('/')
        && !path.ends_with('/')
        && !path.chars().any(char::is_control)
        && !path.split('/').any(|part| part == "..")
}

fn key_of<T: Copy>(from_key: fn(&str) -> Option<T>, key: &Option<String>) -> Option<T> {
    key.as_deref().and_then(from_key)
}

impl WallpaperSettings {
    pub fn is_unset(&self) -> bool {
        *self == Self::default()
    }

    /// The same choices with what cannot be right dropped, one value at a time.
    pub fn sanitized(mut self) -> Self {
        let keep = |key: &mut Option<String>, known: fn(&str) -> bool| {
            *key = key.take().filter(|key| known(key));
        };
        keep(&mut self.kind, |k| Kind::from_key(k).is_some());
        keep(&mut self.shape, |k| Shape::from_key(k).is_some());
        keep(&mut self.direction, |k| Direction::from_key(k).is_some());
        keep(&mut self.theme, |k| Theme::from_key(k).is_some());
        keep(&mut self.fit, |k| Fit::from_key(k).is_some());
        keep(&mut self.image, valid_image_path);
        self.colors = self.colors.filter(|colors| {
            (LEAST_COLORS..=MOST_COLORS).contains(&colors.len())
                && colors.iter().all(|key| Role::from_key(key).is_some())
        });
        self
    }

    pub fn kind(&self) -> Kind {
        key_of(Kind::from_key, &self.kind).unwrap_or_default()
    }

    pub fn theme(&self) -> Theme {
        key_of(Theme::from_key, &self.theme).unwrap_or_default()
    }

    pub fn fit(&self) -> Fit {
        key_of(Fit::from_key, &self.fit).unwrap_or_default()
    }

    /// The path of the picture, if one was chosen and it can be one.
    pub fn image_path(&self) -> Option<&Path> {
        let path = self.image.as_deref().filter(|p| valid_image_path(p))?;
        Some(Path::new(path))
    }

    /// The gradient: what was not chosen is what the first preset has.
    pub fn gradient(&self) -> Gradient {
        let first = &PRESETS[0];
        let chosen: Option<Vec<Role>> = self
            .colors
            .as_ref()
            .map(|keys| keys.iter().filter_map(|k| Role::from_key(k)).collect());
        Gradient {
            shape: key_of(Shape::from_key, &self.shape).unwrap_or(first.shape),
            direction: key_of(Direction::from_key, &self.direction).unwrap_or(first.direction),
            colors: chosen
                .filter(|colors| (LEAST_COLORS..=MOST_COLORS).contains(&colors.len()))
                .unwrap_or_else(|| first.colors.to_vec()),
        }
    }

    /// The colors after the one at `slot` (0 to 2) went to the next of the profile. The third
    /// goes round through "none" too, which is a gradient of two colors.
    pub fn next_colors(&self, slot: usize) -> Vec<Role> {
        let mut colors = self.gradient().colors;
        match (colors.get(slot).copied(), slot) {
            (Some(Role::Bad), 2) => {
                colors.pop();
            }
            (Some(role), _) => {
                if let Some(color) = colors.get_mut(slot) {
                    *color = role.next();
                }
            }
            (None, 2) => colors.push(Role::Base),
            (None, _) => {}
        }
        colors
    }

    /// The preset that is exactly what the gradient is, if one is.
    pub fn preset(&self) -> Option<&'static Preset> {
        let gradient = self.gradient();
        PRESETS.iter().find(|preset| preset.is(&gradient))
    }

    /// The preset after the one the gradient is (the first, if it is none), going round.
    pub fn next_preset(&self) -> &'static Preset {
        let now = self
            .preset()
            .and_then(|p| PRESETS.iter().position(|q| q == p));
        let next = now.map_or(0, |at| at.saturating_add(1));
        PRESETS.iter().cycle().nth(next).unwrap_or(&PRESETS[0])
    }
}

#[cfg(test)]
mod tests;
