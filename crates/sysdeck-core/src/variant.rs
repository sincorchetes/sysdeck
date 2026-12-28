//! A value of D-Bus that owns what it holds, for the settings that sysdeck writes.

use zbus::{OwnedVariant, Variant};

/// `value` as a value that owns what it holds.
// Making one fails for one thing only, a file descriptor that cannot be duplicated, and no setting
// that sysdeck writes holds a file descriptor: the one place of the crate that may panic says why.
#[allow(clippy::expect_used)]
pub(crate) fn owned<'a, T>(value: T) -> OwnedVariant
where
    Variant<'a>: From<T>,
{
    Variant::from(value)
        .try_to_owned()
        .expect("a value with no file descriptor")
}
