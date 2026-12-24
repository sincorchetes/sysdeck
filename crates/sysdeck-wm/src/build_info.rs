//! Which build this is: the version, the commit of sysdeck and the commit of the compositor.

use sysdeck_cli::{UNKNOWN, Version};

const COMPOSITOR: &str = match option_env!("SYSDECK_COMPOSITOR_REV") {
    Some(revision) => revision,
    None => UNKNOWN,
};

pub const VERSION: Version<'static> = Version {
    also: &[("sysdeck-compositor", COMPOSITOR)],
    ..Version::HERE
};
