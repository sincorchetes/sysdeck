//! What libvirt asks polkit for each procedure. The table is not a list beside the procedures:
//! a procedure can only be written through `procedures!`, which makes its constant and its row
//! together, so **a procedure with no row cannot exist** (`docs/design/machines.md`, "polkit
//! actions are verified, not trusted"). The permissions are the `@acl` lines that libvirt writes
//! over each procedure in `remote_protocol.x`.

/// One procedure of the client.
#[derive(Debug, PartialEq, Eq)]
pub struct Row {
    pub name: &'static str,
    pub number: i32,
    /// The group of `protocol` it was written in: `procedure`, `read` or `write`.
    pub group: &'static str,
    /// What libvirt checks, as `object:permission`, for the call as the client makes it. Empty
    /// for the calls of the connection itself, which libvirt does not check (`@acl: none`).
    pub acl: &'static [&'static str],
}

impl Row {
    /// The ids of the polkit actions that decide the call.
    pub fn polkit_actions(&self) -> Vec<String> {
        self.acl
            .iter()
            .map(|permission| polkit_action(permission))
            .collect()
    }
}

/// `domain:init_control` is `org.libvirt.api.domain.init-control`: the object, the permission,
/// and the underscores of the permission become hyphens (the naming of libvirt's polkit driver).
pub fn polkit_action(permission: &str) -> String {
    let (object, name) = permission.split_once(':').unwrap_or((permission, ""));
    format!("org.libvirt.api.{object}.{}", name.replace('_', "-"))
}

/// Makes, for each group, a module with the number of every procedure and its rows, and `table()`
/// with all of them.
macro_rules! procedures {
    ($($(#[$meta:meta])* $group:ident { $($name:ident = $number:literal => [$($acl:literal),*];)* })*) => {
        $(
            $(#[$meta])*
            pub mod $group {
                $(pub const $name: i32 = $number;)*
                pub const ROWS: &[$crate::acl::Row] = &[$(
                    $crate::acl::Row {
                        name: stringify!($name),
                        number: $number,
                        group: stringify!($group),
                        acl: &[$($acl),*],
                    }
                ),*];
            }
        )*

        /// Every procedure the client knows, each with what libvirt asks polkit for it.
        pub fn table() -> impl Iterator<Item = &'static $crate::acl::Row> {
            std::iter::empty() $(.chain($group::ROWS.iter()))*
        }
    };
}
pub(crate) use procedures;

#[cfg(test)]
mod tests;
