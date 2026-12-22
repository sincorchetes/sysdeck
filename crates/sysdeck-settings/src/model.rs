//! What can be changed here, and how a change reaches the configuration.

mod clipboard;
mod wallpaper;

pub use clipboard::{ClipboardChange, ClipboardRow};
use sysdeck_core::bar_indicators::Indicator;
use sysdeck_core::bar_tray::TrayPosition;
use sysdeck_core::config::Config;
use sysdeck_panel::palette::Profile;
pub use wallpaper::{WallpaperChange, WallpaperRow};

/// A module of this build, whether it is on or not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Module {
    pub id: String,
    pub title: String,
}

/// A line that can be chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Row {
    Profile,
    Icons,
    /// Where the icons of the tray are in the bar.
    TrayPosition,
    /// How large the small picture over the corner of an icon of the tray is.
    TrayOverlay,
    /// Where the indicators (Wi-Fi, sound...) are in the bar.
    IndicatorsPlace,
    /// Whether the bar shows this indicator.
    Indicator(Indicator),
    /// A line of the clipboard history.
    Clipboard(ClipboardRow),
    /// Whether a notice about a print job says the name of the document.
    PrintingTitles,
    /// Whether a backup that fails or is late is told to the user.
    BackupTrouble,
    /// Whether a backup that ends well is told to the user.
    BackupSuccess,
    /// A line of the wallpaper.
    Wallpaper(WallpaperRow),
    /// The module at this place of the list.
    Module(usize),
}

/// The rows before the modules, in the order they are drawn: one line each.
fn choices() -> Vec<Row> {
    [
        Row::Profile,
        Row::Icons,
        Row::TrayPosition,
        Row::TrayOverlay,
        Row::IndicatorsPlace,
    ]
    .into_iter()
    .chain(Indicator::ALL.into_iter().map(Row::Indicator))
    .chain(ClipboardRow::ALL.into_iter().map(Row::Clipboard))
    .chain([Row::PrintingTitles, Row::BackupTrouble, Row::BackupSuccess])
    .chain(WallpaperRow::ALL.into_iter().map(Row::Wallpaper))
    .collect()
}

/// Lines before the first module: the choices and the title of the modules.
pub fn lines_before_modules() -> usize {
    choices().len() + 1
}

impl Row {
    /// The rows there are for `modules` modules, in the order they are drawn.
    pub fn all(modules: usize) -> Vec<Row> {
        choices()
            .into_iter()
            .chain((0..modules).map(Row::Module))
            .collect()
    }

    /// The line the row is drawn on.
    pub fn line(self) -> usize {
        match self {
            Row::Module(at) => lines_before_modules() + at,
            choice => choices().iter().position(|row| *row == choice).unwrap_or(0),
        }
    }

    /// The row drawn on `line`, if one is.
    pub fn at_line(line: usize, modules: usize) -> Option<Row> {
        let first = lines_before_modules();
        match line {
            at if at >= first && at - first < modules => Some(Row::Module(at - first)),
            at => choices().get(at).copied(),
        }
    }
}

/// One change of the configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Profile(Profile),
    AsciiIcons(bool),
    TrayPosition(TrayPosition),
    TrayOverlay(u8),
    IndicatorsPlace(TrayPosition),
    Indicator { which: Indicator, on: bool },
    Clipboard(ClipboardChange),
    PrintingTitles(bool),
    BackupTrouble(bool),
    BackupSuccess(bool),
    Wallpaper(WallpaperChange),
    Module { id: String, on: bool },
}

impl Change {
    pub fn apply(&self, config: &mut Config) {
        match self {
            Change::Profile(profile) => config.profile = Some(profile.key().to_owned()),
            Change::AsciiIcons(on) => config.ascii_icons = Some(*on),
            Change::TrayPosition(position) => {
                config.bar_tray.position = Some(position.key().to_owned());
            }
            Change::TrayOverlay(percent) => config.bar_tray.overlay_percent = Some(*percent),
            Change::IndicatorsPlace(place) => {
                config.bar_indicators.place = Some(place.key().to_owned());
            }
            Change::Indicator { which, on } => config.bar_indicators.set(*which, *on),
            Change::Clipboard(change) => change.apply(config),
            Change::PrintingTitles(on) => config.printing.show_titles = Some(*on),
            Change::BackupTrouble(on) => config.backup_notices.trouble = Some(*on),
            Change::BackupSuccess(on) => config.backup_notices.success = Some(*on),
            Change::Wallpaper(change) => change.apply(config),
            Change::Module { id, on } => config.set_enabled(id, *on),
        }
    }
}

/// The profile after `profile` in the list, going round.
pub fn next_profile(profile: Profile) -> Profile {
    let all = Profile::ALL;
    let at = all.iter().position(|p| *p == profile).unwrap_or(0);
    all[(at + 1) % all.len()]
}

#[cfg(test)]
mod tests;
