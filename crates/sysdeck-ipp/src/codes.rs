//! Operation ids and status codes (RFC 8011 and the CUPS extensions).

pub mod operation {
    pub const PRINT_JOB: u16 = 0x0002;
    pub const CANCEL_JOB: u16 = 0x0008;
    pub const GET_JOB_ATTRIBUTES: u16 = 0x0009;
    pub const GET_JOBS: u16 = 0x000A;
    pub const GET_PRINTER_ATTRIBUTES: u16 = 0x000B;
    pub const HOLD_JOB: u16 = 0x000C;
    pub const RELEASE_JOB: u16 = 0x000D;
    pub const RESTART_JOB: u16 = 0x000E;
    pub const CREATE_PRINTER_SUBSCRIPTION: u16 = 0x0016;
    pub const RENEW_SUBSCRIPTION: u16 = 0x001A;
    pub const CANCEL_SUBSCRIPTION: u16 = 0x001B;
    pub const CUPS_GET_DEFAULT: u16 = 0x4001;
    pub const CUPS_GET_PRINTERS: u16 = 0x4002;
    pub const CUPS_GET_CLASSES: u16 = 0x4005;
    pub const CUPS_GET_PPDS: u16 = 0x400C;
}

/// The status code of a response.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Status(pub u16);

impl Status {
    pub const OK: Self = Self(0x0000);
    pub const FORBIDDEN: Self = Self(0x0401);
    pub const NOT_AUTHENTICATED: Self = Self(0x0402);
    pub const NOT_AUTHORIZED: Self = Self(0x0403);
    pub const NOT_FOUND: Self = Self(0x0406);
    /// What cupsd answers to a job that cannot be restarted (its document is gone, or it is not in
    /// a state that allows it).
    pub const NOT_POSSIBLE: Self = Self(0x0404);

    /// `successful-ok` and its two variants: everything below 0x0100.
    pub fn is_success(self) -> bool {
        self.0 < 0x0100
    }

    /// The answers that mean "an administrator must allow this", not "try again".
    pub fn needs_authorization(self) -> bool {
        matches!(
            self,
            Self::FORBIDDEN | Self::NOT_AUTHENTICATED | Self::NOT_AUTHORIZED
        )
    }
}
