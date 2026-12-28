//! The closed lists the wallpaper is chosen from. Each one is known by a key in `config.toml`,
//! goes round with `next` in the Settings panel, and falls back to its default when the key is
//! not one of them.

macro_rules! choice {
    ($(#[$meta:meta])* $name:ident, default $default:ident, {
        $($(#[$vmeta:meta])* $variant:ident => $key:literal),+ $(,)?
    }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum $name {
            $($(#[$vmeta])* $variant),+
        }

        impl Default for $name {
            fn default() -> Self {
                Self::$default
            }
        }

        impl $name {
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];

            pub fn key(self) -> &'static str {
                match self {
                    $(Self::$variant => $key),+
                }
            }

            pub fn from_key(key: &str) -> Option<Self> {
                Self::ALL.iter().copied().find(|choice| choice.key() == key)
            }

            /// The one after this, going round.
            pub fn next(self) -> Self {
                let at = Self::ALL.iter().position(|c| *c == self).unwrap_or(0);
                let after = Self::ALL.iter().copied().cycle().nth(at.saturating_add(1));
                after.unwrap_or(self)
            }
        }
    };
}

choice!(
    /// What the background is made of.
    Kind, default Profile, {
        /// A flat color: the base of the color profile, which it follows.
        Profile => "profile",
        Gradient => "gradient",
        /// One of the backgrounds we draw, in the colors of the profile.
        Theme => "theme",
        Image => "image",
    }
);

choice!(
    /// How a gradient spreads.
    Shape, default Linear, {
        Linear => "linear",
        /// From the middle of the screen out to its corners.
        Radial => "radial",
    }
);

choice!(
    /// Where a linear gradient goes.
    Direction, default Vertical, {
        /// From the top to the bottom.
        Vertical => "vertical",
        /// From the left to the right.
        Horizontal => "horizontal",
        /// From the top left corner to the bottom right one.
        Diagonal => "diagonal",
    }
);

choice!(
    /// A color of the profile, which is where the colors of a gradient come from, so that they
    /// follow the profile.
    Role, default Base, {
        Base => "base",
        Surface => "surface",
        Text => "text",
        Accent => "accent",
        Muted => "muted",
        Good => "good",
        Warn => "warn",
        Bad => "bad",
    }
);

choice!(
    /// The backgrounds that sysdeck draws itself.
    Theme, default Aurora, {
        Aurora => "aurora",
        Horizon => "horizon",
        Grid => "grid",
        Rings => "rings",
        Stripes => "stripes",
    }
);

choice!(
    /// How a picture is put on a screen of another shape.
    Fit, default Fill, {
        /// Covers the screen and crops what does not fit.
        Fill => "fill",
        /// All of it shows, with bars of the background color at the sides.
        Fit => "fit",
        /// Both sides are stretched to the screen, whatever the shape.
        Stretch => "stretch",
        /// At its own size in the middle.
        Center => "center",
        /// Repeated at its own size.
        Tile => "tile",
    }
);
