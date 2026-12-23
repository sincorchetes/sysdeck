//! What is read from `/proc` and `/sys` is the kernel's, but it is read with a bound all the same: a
//! text or a list that is longer than it can be is an error, never a cut.

use std::io::Read;

use crate::host::HostError;

/// All of `source` as text, if it is at most `max` bytes.
pub(crate) fn read_bounded(source: impl Read, max: u64) -> Result<String, HostError> {
    let mut text = String::new();
    source
        .take(max.saturating_add(1))
        .read_to_string(&mut text)
        .map_err(|_| HostError)?;
    if text.len() as u64 > max {
        return Err(HostError);
    }
    Ok(text)
}

/// Every item, if there are at most `max` and none is an error. At most `max + 1` are asked for.
pub(crate) fn collect_bounded<T>(
    items: impl Iterator<Item = Result<T, HostError>>,
    max: usize,
) -> Result<Vec<T>, HostError> {
    let all = items
        .take(max.saturating_add(1))
        .collect::<Result<Vec<T>, HostError>>()?;
    if all.len() > max {
        return Err(HostError);
    }
    Ok(all)
}

#[cfg(test)]
mod tests;
