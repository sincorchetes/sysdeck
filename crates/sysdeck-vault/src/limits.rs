//! Every bound of the vault, in one place. What is read from a file or from a caller is checked
//! against these before anything is allocated.

/// Most slots a vault has.
pub const MAX_SLOTS: usize = 8;
/// Most entries a vault holds.
pub const MAX_ENTRIES: usize = 4096;
/// Most attributes of an entry, and the longest name and value of one.
pub const MAX_ATTRIBUTES: usize = 32;
pub const MAX_ATTRIBUTE_NAME: usize = 64;
pub const MAX_ATTRIBUTE_VALUE: usize = 2048;
/// Longest name of an entry, its notes, and its secret.
pub const MAX_NAME: usize = 256;
pub const MAX_NOTES: usize = 16 * 1024;
pub const MAX_SECRET: usize = 64 * 1024;
/// Largest vault file, and so the largest body.
pub const MAX_FILE: usize = 16 * 1024 * 1024;

/// The parameters of Argon2id that a file may ask for: more than this is refused, so that a file
/// made for it cannot ask for gigabytes or for hours.
pub const MAX_MEMORY_KIB: u32 = 256 * 1024;
pub const MAX_PASSES: u32 = 10;
pub const MAX_LANES: u32 = 4;
/// The least that is taken: what the library itself needs.
pub const MIN_MEMORY_KIB: u32 = 8;

/// What a new vault is made with: 64 MiB, 3 passes, 1 lane.
pub const DEFAULT_MEMORY_KIB: u32 = 64 * 1024;
pub const DEFAULT_PASSES: u32 = 3;
pub const DEFAULT_LANES: u32 = 1;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bounds_are_the_ones_of_the_design() {
        assert_eq!(MAX_FILE, 16_777_216);
        assert_eq!(MAX_MEMORY_KIB, 262_144);
        assert_eq!(MAX_NOTES, 16_384);
        assert_eq!(MAX_SECRET, 65_536);
        assert_eq!(DEFAULT_MEMORY_KIB, 65_536);
    }
}
