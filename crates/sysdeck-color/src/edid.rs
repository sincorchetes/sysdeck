//! What a monitor says of its own color in its EDID: the primaries and the curve of its panel, how
//! many bits of each color it takes, and, in the extension of CTA-861, whether it does HDR and
//! with which curves. It is what any color management of the compositor has to start from, and
//! what tells whether HDR is even possible on a screen before anything is built for it.
//!
//! An EDID comes from the monitor, and a cable or a switch can say anything: no length is
//! trusted, nothing is indexed past what there is, and what does not make sense is an error or is
//! left out, never a panic.

/// The most bytes read: the base block and the 255 extensions the format allows.
pub const MAX_BYTES: usize = 128 * 256;

const BLOCK: usize = 128;
const HEADER: [u8; 8] = [0x00, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x00];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EdidError {
    /// Fewer bytes than the base block.
    Short,
    /// It does not begin as an EDID does.
    NotAnEdid,
    /// More than the format can hold.
    TooLong,
}

/// The curves of light that a monitor says it can show (CTA-861, "HDR static metadata").
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Eotfs {
    /// The traditional one, of SDR.
    pub sdr: bool,
    /// The traditional one with the range of HDR.
    pub hdr_gamma: bool,
    /// SMPTE ST 2084: PQ, what HDR10 uses.
    pub pq: bool,
    /// Hybrid log-gamma.
    pub hlg: bool,
}

/// What the monitor says of how bright it gets, in nits (cd/m²).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Hdr {
    pub eotfs: Eotfs,
    pub max_nits: Option<f32>,
    pub average_nits: Option<f32>,
    pub min_nits: Option<f32>,
}

impl Hdr {
    /// Whether it takes a curve that is meant for HDR content.
    pub fn is_hdr(&self) -> bool {
        self.eotfs.pq || self.eotfs.hlg
    }
}

/// The corners of the triangle of colors of the panel, and its white, as the points x, y of the
/// CIE 1931 diagram.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Primaries {
    pub red: (f32, f32),
    pub green: (f32, f32),
    pub blue: (f32, f32),
    pub white: (f32, f32),
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Display {
    /// Bits of each color that it takes, if it is digital and says it.
    pub bits: Option<u8>,
    /// The exponent of the curve of the panel, if it says it.
    pub gamma: Option<f32>,
    pub primaries: Option<Primaries>,
    pub hdr: Option<Hdr>,
    /// Whether it says it takes BT.2020 (wide gamut) in RGB.
    pub bt2020: bool,
}

fn at(bytes: &[u8], index: usize) -> Option<u8> {
    bytes.get(index).copied()
}

/// A coordinate of the diagram: ten bits, the high eight in one byte and the low two in another.
fn coordinate(bytes: &[u8], high: usize, low_byte: usize, shift: u32) -> Option<f32> {
    let high = u16::from(at(bytes, high)?);
    let low = u16::from(at(bytes, low_byte)? >> shift & 0b11);
    Some(f32::from(high << 2 | low) / 1024.0)
}

fn primaries(base: &[u8]) -> Option<Primaries> {
    let point = |x: usize, y: usize, low: usize, shift: u32| {
        Some((
            coordinate(base, x, low, shift.saturating_add(2))?,
            coordinate(base, y, low, shift)?,
        ))
    };
    let found = Primaries {
        red: point(27, 28, 25, 4)?,
        green: point(29, 30, 25, 0)?,
        blue: point(31, 32, 26, 4)?,
        white: point(33, 34, 26, 0)?,
    };
    // A monitor that says nothing has all of it at zero.
    let all_zero = [found.red, found.green, found.blue, found.white]
        .iter()
        .all(|(x, y)| *x == 0.0 && *y == 0.0);
    (!all_zero).then_some(found)
}

fn bits(base: &[u8]) -> Option<u8> {
    let input = at(base, 20)?;
    if input & 0x80 == 0 {
        return None;
    }
    match input >> 4 & 0b111 {
        1 => Some(6),
        2 => Some(8),
        3 => Some(10),
        4 => Some(12),
        5 => Some(14),
        6 => Some(16),
        _ => None,
    }
}

fn gamma(base: &[u8]) -> Option<f32> {
    match at(base, 23)? {
        0xff => None,
        value => Some((f32::from(value) + 100.0) / 100.0),
    }
}

/// The luminance that a code of one byte stands for (CTA-861.3).
fn nits(code: u8) -> f32 {
    50.0 * (f32::from(code) / 32.0).exp2()
}

fn hdr(payload: &[u8]) -> Hdr {
    let flags = at(payload, 0).unwrap_or(0);
    let max = at(payload, 2).filter(|code| *code != 0).map(nits);
    let min = at(payload, 4).zip(max).map(|(code, max)| {
        let share = f32::from(code) / 255.0;
        max * share * share / 100.0
    });
    Hdr {
        eotfs: Eotfs {
            sdr: flags & 0b0001 != 0,
            hdr_gamma: flags & 0b0010 != 0,
            pq: flags & 0b0100 != 0,
            hlg: flags & 0b1000 != 0,
        },
        max_nits: max,
        average_nits: at(payload, 3).filter(|code| *code != 0).map(nits),
        min_nits: min,
    }
}

/// The data blocks of an extension of CTA-861, which sits between its fourth byte and where the
/// detailed timings begin.
fn extension(block: &[u8], display: &mut Display) {
    let Some(end) = at(block, 2).map(usize::from) else {
        return;
    };
    let mut place = 4;
    while place < end.min(BLOCK) {
        let Some(header) = at(block, place) else {
            return;
        };
        let (tag, length) = (header >> 5, usize::from(header & 0x1f));
        let payload =
            block.get(place.saturating_add(1)..place.saturating_add(1).saturating_add(length));
        // Tag 7 says that the next byte is the real tag.
        if let (7, Some([extended, rest @ ..])) = (tag, payload) {
            match extended {
                6 => display.hdr = Some(hdr(rest)),
                5 => display.bt2020 = at(rest, 0).is_some_and(|flags| flags & 0x80 != 0),
                _ => {}
            }
        }
        place = place.saturating_add(length).saturating_add(1);
    }
}

/// What the EDID of a monitor says of its color.
pub fn parse(bytes: &[u8]) -> Result<Display, EdidError> {
    if bytes.len() > MAX_BYTES {
        return Err(EdidError::TooLong);
    }
    let base = bytes.get(..BLOCK).ok_or(EdidError::Short)?;
    if base.get(..HEADER.len()) != Some(&HEADER[..]) {
        return Err(EdidError::NotAnEdid);
    }
    let mut display = Display {
        bits: bits(base),
        gamma: gamma(base),
        primaries: primaries(base),
        ..Display::default()
    };
    for block in bytes.get(BLOCK..).unwrap_or_default().chunks(BLOCK) {
        // CTA-861 is tag 2; the others (video timings, DisplayID) say nothing of color here.
        if at(block, 0) == Some(0x02) {
            extension(block, &mut display);
        }
    }
    Ok(display)
}

#[cfg(test)]
mod tests;
