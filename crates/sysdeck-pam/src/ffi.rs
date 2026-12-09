//! The functions of PAM this crate calls, declared by hand (row U1 of
//! `docs/design/pam-binding.md`). No `bindgen`: the signatures are those of `pam_appl.h` and
//! `_pam_types.h` of Linux-PAM, and a test builds a C file against the real header and compares
//! the layouts of the structs with these declarations.
//!
//! Only declarations are here. Each call is made from [`crate::raw`], where the reason it is
//! sound is written.

use std::ffi::{c_char, c_int, c_void};

use crate::converse::PamConv;

/// A `pam_handle_t`. It is only ever behind a pointer, and never read or built here.
pub(crate) enum PamHandle {}

// Every value of `_pam_types.h` that this crate uses is here and nowhere else, so that the test of
// the layouts (`layout_tests.rs`) can check each one against the real header.
//
// The return codes. What each means for a login is the table in `failure.rs`.
pub(crate) const PAM_SUCCESS: c_int = 0;
pub(crate) const PAM_BUF_ERR: c_int = 5;
pub(crate) const PAM_PERM_DENIED: c_int = 6;
pub(crate) const PAM_AUTH_ERR: c_int = 7;
pub(crate) const PAM_USER_UNKNOWN: c_int = 10;
pub(crate) const PAM_MAXTRIES: c_int = 11;
pub(crate) const PAM_NEW_AUTHTOK_REQD: c_int = 12;
pub(crate) const PAM_ACCT_EXPIRED: c_int = 13;
pub(crate) const PAM_CONV_ERR: c_int = 19;
pub(crate) const PAM_ABORT: c_int = 26;

// The message styles. The ones of Linux-PAM's extensions (5, a yes/no question, and 7, binary
// data) are not here on purpose: they are refused.
pub(crate) const PAM_PROMPT_ECHO_OFF: c_int = 1;
pub(crate) const PAM_PROMPT_ECHO_ON: c_int = 2;
pub(crate) const PAM_ERROR_MSG: c_int = 3;
pub(crate) const PAM_TEXT_INFO: c_int = 4;

// `PAM_MAX_NUM_MSG` and `PAM_MAX_MSG_SIZE` of Linux-PAM.
pub(crate) const MAX_NUM_MSG: usize = 32;
pub(crate) const MAX_MSG_SIZE: usize = 512;

// The flags and items of `_pam_types.h`, by value.
pub(crate) const PAM_SILENT: c_int = 0x8000;
pub(crate) const PAM_DISALLOW_NULL_AUTHTOK: c_int = 0x0001;
pub(crate) const PAM_ESTABLISH_CRED: c_int = 0x0002;
pub(crate) const PAM_DELETE_CRED: c_int = 0x0004;
pub(crate) const PAM_REINITIALIZE_CRED: c_int = 0x0008;
pub(crate) const PAM_USER: c_int = 2;
pub(crate) const PAM_TTY: c_int = 3;

/// `PAM_SYSTEM_ERR`: what is reported when PAM gives something that cannot be used.
pub(crate) const PAM_SYSTEM_ERR: c_int = 4;

#[allow(unsafe_code)]
#[link(name = "pam")]
unsafe extern "C" {
    pub(crate) fn pam_start(
        service_name: *const c_char,
        user: *const c_char,
        conversation: *const PamConv,
        pamh: *mut *mut PamHandle,
    ) -> c_int;

    /// Starts with a folder of services of the caller's. Only the tests use it: a login must
    /// never read its configuration from anywhere but the system's.
    #[cfg(test)]
    pub(crate) fn pam_start_confdir(
        service_name: *const c_char,
        user: *const c_char,
        conversation: *const PamConv,
        confdir: *const c_char,
        pamh: *mut *mut PamHandle,
    ) -> c_int;

    pub(crate) fn pam_end(pamh: *mut PamHandle, pam_status: c_int) -> c_int;
    pub(crate) fn pam_authenticate(pamh: *mut PamHandle, flags: c_int) -> c_int;
    pub(crate) fn pam_acct_mgmt(pamh: *mut PamHandle, flags: c_int) -> c_int;
    pub(crate) fn pam_setcred(pamh: *mut PamHandle, flags: c_int) -> c_int;
    pub(crate) fn pam_open_session(pamh: *mut PamHandle, flags: c_int) -> c_int;
    pub(crate) fn pam_close_session(pamh: *mut PamHandle, flags: c_int) -> c_int;
    pub(crate) fn pam_get_item(
        pamh: *const PamHandle,
        item_type: c_int,
        item: *mut *const c_void,
    ) -> c_int;
    /// Copies the item (`TRY_SET` in `pam_item.c` duplicates it).
    pub(crate) fn pam_set_item(
        pamh: *mut PamHandle,
        item_type: c_int,
        item: *const c_void,
    ) -> c_int;
    /// `NAME=value` sets, and copies the string (`_pam_strdup` in `pam_env.c`).
    pub(crate) fn pam_putenv(pamh: *mut PamHandle, name_value: *const c_char) -> c_int;
    /// A NULL-terminated array of `malloc`'d `NAME=value` strings that the caller frees, or NULL
    /// on failure.
    pub(crate) fn pam_getenvlist(pamh: *mut PamHandle) -> *mut *mut c_char;
}
