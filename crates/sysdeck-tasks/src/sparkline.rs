//! A run of readings drawn as a few characters, one per stretch of time, so a unit's CPU
//! of the last minutes can be read at a glance next to its number.

/// From the smallest bar to the tallest.
const BARS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];

/// The tallest bar stands for at least this much, so a unit that idles at 0.1 % does not
/// look as busy as one at 90 % just because it is the busiest it has been.
const FLOOR: f64 = 10.0;

/// The last `width` stretches of `bucket` readings each, newest at the right, drawn as
/// bars: each stretch shows the highest reading in it, scaled to the highest of them all
/// (or to [`FLOOR`] if that is lower). Fewer readings than that leave the left blank.
pub fn draw(values: &[f64], width: usize, bucket: usize) -> String {
    let bucket = bucket.max(1);
    let wanted = width * bucket;
    let recent = &values[values.len().saturating_sub(wanted)..];
    let mut peaks: Vec<f64> = recent
        .rchunks(bucket)
        .map(|chunk| chunk.iter().copied().fold(0.0, f64::max))
        .collect();
    peaks.reverse();
    let scale = peaks.iter().copied().fold(FLOOR, f64::max);
    let bars: String = peaks.iter().map(|peak| bar(*peak, scale)).collect();
    format!("{bars:>width$}")
}

fn bar(value: f64, scale: f64) -> char {
    let level = (value / scale * (BARS.len() - 1) as f64).round();
    BARS[(level.max(0.0) as usize).min(BARS.len() - 1)]
}

#[cfg(test)]
mod tests;
