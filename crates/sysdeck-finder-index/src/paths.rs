//! What a path of the index may be. It is checked when the index is written and again when it is
//! read, because a file that comes from disk is not trusted: a path that was joined to the home
//! as it came could leave it.

/// The longest path, in bytes: what Linux takes for a whole path.
pub const MAX_PATH_BYTES: usize = 4096;

/// Whether `path` is relative to the home and made of plain parts.
pub fn is_valid_path(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= MAX_PATH_BYTES
        && !path.contains('\0')
        && path
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
}

#[cfg(test)]
mod tests;
