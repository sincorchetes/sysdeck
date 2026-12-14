//! The `vcgt` tag of an ICC profile: the curve that a monitor needs to show what it should.
//! A profile comes from a file, so it is untrusted: every size and count is checked against
//! the bytes there are before anything is read or allocated.

/// The largest profile that is read; the file is checked against it before it is read.
pub const MAX_PROFILE_BYTES: usize = 16 * 1024 * 1024;

/// Tags a profile may list; the usual ones have fewer than 40.
const MAX_TAGS: u32 = 1024;
/// Entries of a table of a curve.
const MAX_ENTRIES: usize = 16 * 1024;
/// What a curve given by a formula is sampled into.
const SAMPLES: usize = 256;

const HEADER: usize = 128;
const TAG_SIZE: usize = 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IccError {
    TooBig,
    NotAProfile,
    Truncated,
    Unsupported,
}

/// What each of red, green and blue is shown as, from 0 to 1: `entries` evenly spaced from
/// black to white, joined by straight lines.
#[derive(Debug, Clone, PartialEq)]
pub struct Curve {
    channels: [Vec<u16>; 3],
}

impl Curve {
    fn new(channels: [Vec<u16>; 3]) -> Result<Self, IccError> {
        let fits = |entries: &Vec<u16>| (2..=MAX_ENTRIES).contains(&entries.len());
        if !channels.iter().all(fits) {
            return Err(IccError::Unsupported);
        }
        Ok(Self { channels })
    }

    /// The value of `channel` (0 red, 1 green, 2 blue) at `x`, from 0 (black) to 1 (white).
    pub fn sample(&self, channel: usize, x: f32) -> f32 {
        let entries = &self.channels[channel.min(2)];
        let at = x.clamp(0.0, 1.0) * (entries.len() - 1) as f32;
        // `at` is at most the last entry, so is its floor.
        let below = at.floor() as usize;
        let above = (below + 1).min(entries.len() - 1);
        let (low, high) = (f32::from(entries[below]), f32::from(entries[above]));
        (low + (high - low) * (at - below as f32)) / 65535.0
    }
}

fn be32(bytes: &[u8], at: usize) -> Result<u32, IccError> {
    let end = at.checked_add(4).ok_or(IccError::Truncated)?;
    let found = bytes.get(at..end).ok_or(IccError::Truncated)?;
    Ok(u32::from_be_bytes([found[0], found[1], found[2], found[3]]))
}

fn be16(bytes: &[u8], at: usize) -> Result<u16, IccError> {
    let end = at.checked_add(2).ok_or(IccError::Truncated)?;
    let found = bytes.get(at..end).ok_or(IccError::Truncated)?;
    Ok(u16::from_be_bytes([found[0], found[1]]))
}

/// The curve of the profile, `None` if it has none.
pub fn vcgt(profile: &[u8]) -> Result<Option<Curve>, IccError> {
    if profile.len() > MAX_PROFILE_BYTES {
        return Err(IccError::TooBig);
    }
    if profile.get(36..40) != Some(b"acsp") {
        return Err(IccError::NotAProfile);
    }
    let tags = be32(profile, HEADER)?;
    if tags > MAX_TAGS {
        return Err(IccError::NotAProfile);
    }
    for tag in 0..tags as usize {
        let entry = HEADER + 4 + tag * TAG_SIZE;
        // A table that lists more tags than the profile has is broken, not without the curve.
        let signature = profile.get(entry..entry + 4).ok_or(IccError::Truncated)?;
        if signature == b"vcgt" {
            return curve(tag_data(profile, entry)?).map(Some);
        }
    }
    Ok(None)
}

/// What the tag listed at `entry` holds.
fn tag_data(profile: &[u8], entry: usize) -> Result<&[u8], IccError> {
    let offset = be32(profile, entry + 4)? as usize;
    let size = be32(profile, entry + 8)? as usize;
    let end = offset.checked_add(size).ok_or(IccError::Truncated)?;
    profile.get(offset..end).ok_or(IccError::Truncated)
}

fn curve(data: &[u8]) -> Result<Curve, IccError> {
    if data.get(0..4) != Some(b"vcgt") {
        return Err(IccError::NotAProfile);
    }
    match be32(data, 8)? {
        0 => table(data),
        1 => formula(data),
        _ => Err(IccError::Unsupported),
    }
}

/// The curve as values of 1 or 2 bytes for one channel or the three.
fn table(data: &[u8]) -> Result<Curve, IccError> {
    let channels = usize::from(be16(data, 12)?);
    let entries = usize::from(be16(data, 14)?);
    let width = usize::from(be16(data, 16)?);
    if !matches!(channels, 1 | 3) || !matches!(width, 1 | 2) || entries < 2 {
        return Err(IccError::Unsupported);
    }
    let needed = channels * entries * width;
    let body = data.get(18..).filter(|body| body.len() >= needed);
    let body = body.ok_or(IccError::Truncated)?;
    let value = |at: usize| -> u16 {
        if width == 2 {
            u16::from_be_bytes([body[at], body[at + 1]])
        } else {
            u16::from(body[at]) * 257
        }
    };
    let channel = |channel: usize| -> Vec<u16> {
        // One channel is every channel.
        let from = if channels == 1 {
            0
        } else {
            channel * entries * width
        };
        (0..entries)
            .map(|entry| value(from + entry * width))
            .collect()
    };
    Curve::new([channel(0), channel(1), channel(2)])
}

/// The curve as `min + (max - min) * level ^ gamma` for each channel.
fn formula(data: &[u8]) -> Result<Curve, IccError> {
    let fixed =
        |at: usize| -> Result<f32, IccError> { Ok(be32(data, at)? as i32 as f32 / 65536.0) };
    let mut channels: [Vec<u16>; 3] = Default::default();
    for (at, samples) in channels.iter_mut().enumerate() {
        let from = 12 + at * 12;
        let (gamma, min, max) = (fixed(from)?, fixed(from + 4)?, fixed(from + 8)?);
        if !gamma.is_finite() || gamma <= 0.0 {
            return Err(IccError::Unsupported);
        }
        *samples = (0..SAMPLES)
            .map(|level| {
                let x = level as f32 / (SAMPLES - 1) as f32;
                let seen = min + (max - min) * x.powf(gamma);
                (seen.clamp(0.0, 1.0) * 65535.0 + 0.5) as u16
            })
            .collect();
    }
    Curve::new(channels)
}

#[cfg(test)]
mod tests;
