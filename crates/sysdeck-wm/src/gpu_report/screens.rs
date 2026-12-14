//! What a monitor and the driver of its card say of color: whether HDR can be shown on it at all,
//! and whether the night light and the curve of a profile can be given to the card. It is
//! gathered by [`super::connectors`]; what is concluded from it is here, with no card, so that it
//! can be tested with any monitor.

use sysdeck_color::{Display, Hdr};

use super::facts::{Finding, Level};

/// The least entries of the table of gamma that a card must have to be given a curve: the night
/// light is a ramp of this size.
const LEAST_GAMMA: u64 = 256;

/// What was found out about one monitor that is plugged in.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Screen {
    pub name: String,
    pub card: String,
    /// What its EDID says, if it could be read.
    pub display: Option<Display>,
    /// The values of the property `Colorspace` of its connector, if it has one.
    pub colorspaces: Option<Vec<String>>,
    /// Whether the connector has `HDR_OUTPUT_METADATA`.
    pub hdr_metadata: bool,
    /// The least and the most of `max bpc`, if the connector says.
    pub max_bpc: Option<(u64, u64)>,
    pub vrr_capable: Option<bool>,
    /// The size of the table of gamma of its CRTC, if it has one.
    pub gamma_lut: Option<u64>,
    pub degamma_lut: bool,
    pub ctm: bool,
}

fn finding(level: Level, text: impl Into<String>) -> Finding {
    Finding {
        level,
        text: text.into(),
    }
}

fn hdr_of(screen: &Screen) -> Option<Hdr> {
    screen.display.as_ref()?.hdr
}

fn offers_bt2020(screen: &Screen) -> bool {
    screen
        .colorspaces
        .as_ref()
        .is_some_and(|all| all.iter().any(|name| name.contains("BT2020")))
}

/// Whether everything that HDR needs on this screen is there: a monitor that takes a curve of HDR,
/// a way to tell it that one is coming, and a colorspace of wide gamut to tell it with.
pub fn hdr_possible(screen: &Screen) -> bool {
    hdr_of(screen).is_some_and(|hdr| hdr.is_hdr()) && screen.hdr_metadata && offers_bt2020(screen)
}

/// What can and cannot be done with the color of this screen.
pub fn findings(screen: &Screen) -> Vec<Finding> {
    let mut found = Vec::new();
    let monitor = match (&screen.display, hdr_of(screen)) {
        (None, _) => finding(
            Level::Warn,
            "its EDID could not be read: nothing is known of its panel",
        ),
        (Some(_), Some(hdr)) if hdr.is_hdr() => {
            finding(Level::Fine, "the monitor says it takes HDR (PQ or HLG)")
        }
        (Some(_), _) => finding(Level::Warn, "the monitor says no curve of HDR: SDR only"),
    };
    found.push(monitor);
    let kernel = |level_if_so: bool, so: &str, not: &str| {
        let (level, text) = if level_if_so {
            (Level::Fine, so)
        } else {
            (Level::Warn, not)
        };
        finding(level, text)
    };
    found.push(kernel(
        screen.hdr_metadata,
        "HDR_OUTPUT_METADATA: the compositor can tell the monitor what HDR it sends",
        "no HDR_OUTPUT_METADATA: the driver gives no way to tell the monitor that HDR comes",
    ));
    found.push(kernel(
        offers_bt2020(screen),
        "Colorspace offers BT.2020: wide gamut can be asked for",
        "Colorspace offers no BT.2020 (or there is no such property): no wide gamut",
    ));
    found.push(kernel(
        screen.max_bpc.is_some_and(|(_, most)| most >= 10),
        "max bpc reaches 10 bits: HDR does not band",
        "max bpc below 10 bits (or not said): HDR would band",
    ));
    found.push(kernel(
        screen.gamma_lut.is_some_and(|size| size >= LEAST_GAMMA),
        "GAMMA_LUT: the night light and the curve of a profile can be given to the card",
        "no usable GAMMA_LUT: the night light and profiles cannot be applied here",
    ));
    found
}

fn nits(value: Option<f32>) -> String {
    value.map_or_else(|| "not said".to_owned(), |nits| format!("{nits:.0}"))
}

fn curves(hdr: &Hdr) -> String {
    let names = [
        (hdr.eotfs.sdr, "SDR"),
        (hdr.eotfs.hdr_gamma, "gamma of HDR"),
        (hdr.eotfs.pq, "PQ"),
        (hdr.eotfs.hlg, "HLG"),
    ];
    let said: Vec<&str> = names
        .iter()
        .filter(|(on, _)| *on)
        .map(|(_, name)| *name)
        .collect();
    said.join(" ")
}

/// What the monitor says of its panel, in a line.
fn panel(screen: &Screen) -> String {
    let Some(display) = &screen.display else {
        return "panel: not known".to_owned();
    };
    let bits = display
        .bits
        .map_or("bits not said".to_owned(), |bits| format!("{bits} bits"));
    let gamma = display.gamma.map_or("gamma not said".to_owned(), |gamma| {
        format!("gamma {gamma:.1}")
    });
    let primaries = display
        .primaries
        .map_or("primaries not said".to_owned(), |p| {
            format!(
                "R {:.3},{:.3} G {:.3},{:.3} B {:.3},{:.3} W {:.4},{:.4}",
                p.red.0, p.red.1, p.green.0, p.green.1, p.blue.0, p.blue.1, p.white.0, p.white.1
            )
        });
    let wide = if display.bt2020 { ", BT.2020" } else { "" };
    format!("panel: {bits}, {gamma}, {primaries}{wide}")
}

/// What is said of one monitor.
pub fn render(screen: &Screen) -> String {
    let mut text = format!(
        "-- {} ({})\n  {}\n",
        screen.name,
        screen.card,
        panel(screen)
    );
    if let Some(hdr) = hdr_of(screen) {
        text.push_str(&format!(
            "  hdr: {} ; at most {} nits, {} on average, {} at least\n",
            curves(&hdr),
            nits(hdr.max_nits),
            nits(hdr.average_nits),
            nits(hdr.min_nits)
        ));
    }
    let spaces = screen
        .colorspaces
        .as_ref()
        .map_or("none".to_owned(), |all| all.join(", "));
    let bpc = screen
        .max_bpc
        .map_or("not said".to_owned(), |(least, most)| {
            format!("{least} to {most}")
        });
    text.push_str(&format!(
        "  driver: Colorspace [{spaces}] ; max bpc {bpc} ; gamma table {} ; degamma {} ; matrix {} ; vrr {}\n",
        screen.gamma_lut.map_or("none".to_owned(), |size| size.to_string()),
        if screen.degamma_lut { "yes" } else { "no" },
        if screen.ctm { "yes" } else { "no" },
        screen.vrr_capable.map_or("not said", |on| if on { "capable" } else { "no" }),
    ));
    for found in findings(screen) {
        let mark = match found.level {
            Level::Fine => "ok     ",
            Level::Warn => "warn   ",
            Level::Missing => "MISSING",
        };
        text.push_str(&format!("  {mark} {}\n", found.text));
    }
    text.push_str(&format!(
        "  HDR on this screen: {}\n",
        if hdr_possible(screen) {
            "possible"
        } else {
            "not possible as it is"
        }
    ));
    text
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
