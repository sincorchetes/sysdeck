//! The handle of PAM, and what has to happen to it whatever happens to the code that holds it.
//!
//! Rows U2, U8 and U10 of `docs/design/pam-binding.md`. [`Raw`] owns the handle and the box of the
//! conversation. What it opened it closes when it is dropped, in the order `login` does (close the
//! session, delete the credentials, `pam_end`), so no way out of a login leaves a session open:
//! not an error, not a `?`, not a panic. This is what greetd's worker gets wrong (audit G-8).

use std::{
    ffi::{CStr, CString, c_char, c_int, c_void},
    ptr,
};

use crate::{
    Conversation, EnvName, EnvValue, EnvVar, Failure, Service, Step, TtyName, UserName,
    converse::{PamConv, converse, free_with_libc},
    envlist,
    ffi::{
        PAM_BUF_ERR, PAM_DELETE_CRED, PAM_DISALLOW_NULL_AUTHTOK, PAM_ESTABLISH_CRED,
        PAM_REINITIALIZE_CRED, PAM_SILENT, PAM_SYSTEM_ERR, PAM_TTY, PAM_USER, PamHandle,
        pam_acct_mgmt, pam_authenticate, pam_close_session, pam_end, pam_get_item, pam_getenvlist,
        pam_open_session, pam_putenv, pam_set_item, pam_setcred, pam_start,
    },
};

/// Not `Send` and not `Sync`, by having raw pointers: one login, one thread.
pub(crate) struct Raw {
    /// From a successful `pam_start`, and not ended until the drop. Never null.
    handle: *mut PamHandle,
    /// The box that `converse` reads, made by `start_with` and freed after `pam_end`.
    conversation: *mut Box<dyn Conversation>,
    /// The status for `pam_end`, which the cleanup of modules reads: the first failure, or 0.
    last: c_int,
    /// `pam_setcred(ESTABLISH_CRED)` succeeded and has not been deleted.
    credentials: bool,
    /// `pam_open_session` succeeded and has not been closed.
    session: bool,
}

impl Raw {
    #[allow(unsafe_code)]
    pub(crate) fn start(
        service: &Service,
        user: &UserName,
        conversation: Box<dyn Conversation>,
    ) -> Result<Self, Failure> {
        let (Some(service), Some(user)) = (service.to_c_string(), user.to_c_string()) else {
            return Err(Failure::unavailable(PAM_BUF_ERR));
        };
        Self::start_with(conversation, |conv, handle| {
            // SAFETY (U2): both names are `CString`s that outlive the call; `conv` and `handle`
            // are valid for it. `pam_start` copies the `pam_conv` struct, and what its
            // `appdata_ptr` points to is kept by `start_with` until `pam_end`.
            unsafe { pam_start(service.as_ptr(), user.as_ptr(), conv, handle) }
        })
    }

    /// Starts with a folder of services of the test's own, so nothing of `/etc/pam.d` is read.
    #[cfg(test)]
    #[allow(unsafe_code)]
    pub(crate) fn start_in(
        confdir: &CStr,
        service: &Service,
        user: &UserName,
        conversation: Box<dyn Conversation>,
    ) -> Result<Self, Failure> {
        let (Some(service), Some(user)) = (service.to_c_string(), user.to_c_string()) else {
            return Err(Failure::unavailable(PAM_BUF_ERR));
        };
        Self::start_with(conversation, |conv, handle| {
            // SAFETY (U2): as `start`, and `confdir` outlives the call.
            unsafe {
                crate::ffi::pam_start_confdir(
                    service.as_ptr(),
                    user.as_ptr(),
                    conv,
                    confdir.as_ptr(),
                    handle,
                )
            }
        })
    }

    #[allow(unsafe_code)]
    fn start_with(
        conversation: Box<dyn Conversation>,
        call: impl FnOnce(*const PamConv, *mut *mut PamHandle) -> c_int,
    ) -> Result<Self, Failure> {
        // A box in a box, so that what PAM is given is a pointer and not a fat pointer.
        let appdata = Box::into_raw(Box::new(conversation));
        let conv = PamConv {
            conv: Some(converse),
            appdata_ptr: appdata.cast::<c_void>(),
        };
        let mut handle: *mut PamHandle = ptr::null_mut();
        let code = call(&conv, &mut handle);
        if code != 0 || handle.is_null() {
            // SAFETY: `appdata` is the box made above. A start that failed gives no handle, so
            // nothing of PAM has kept the pointer.
            drop(unsafe { Box::from_raw(appdata) });
            let code = if code == 0 { PAM_SYSTEM_ERR } else { code };
            return Err(Failure::check(Step::Start, code)
                .err()
                .unwrap_or_else(|| Failure::unavailable(code)));
        }
        Ok(Self {
            handle,
            conversation: appdata,
            last: 0,
            credentials: false,
            session: false,
        })
    }

    /// Keeps the status that `pam_end` will be given: **the first failure**, or 0 if there was
    /// none. The manual says the last status, but after a failure the steps that undo what was
    /// done succeed, and then the modules would clean up as for a login that went well; they are
    /// told instead which failure ended it.
    fn done(&mut self, code: c_int) -> c_int {
        if self.last == 0 {
            self.last = code;
        }
        code
    }

    /// With `PAM_DISALLOW_NULL_AUTHTOK`: an empty password is not a password.
    #[allow(unsafe_code)]
    pub(crate) fn authenticate(&mut self) -> c_int {
        // SAFETY (U2): the handle is live, as the states and the drop are the only holders.
        let code = unsafe { pam_authenticate(self.handle, PAM_DISALLOW_NULL_AUTHTOK) };
        self.done(code)
    }

    #[allow(unsafe_code)]
    pub(crate) fn check_account(&mut self) -> c_int {
        // SAFETY (U2): as above.
        let code = unsafe { pam_acct_mgmt(self.handle, 0) };
        self.done(code)
    }

    #[allow(unsafe_code)]
    pub(crate) fn establish_credentials(&mut self) -> c_int {
        // SAFETY (U2): as above.
        let code = unsafe { pam_setcred(self.handle, PAM_ESTABLISH_CRED) };
        self.credentials |= code == 0;
        self.done(code)
    }

    #[allow(unsafe_code)]
    pub(crate) fn open_session(&mut self) -> c_int {
        // SAFETY (U2): as above.
        let code = unsafe { pam_open_session(self.handle, 0) };
        self.session |= code == 0;
        self.done(code)
    }

    #[allow(unsafe_code)]
    pub(crate) fn reinitialize_credentials(&mut self) -> c_int {
        // SAFETY (U2): as above.
        let code = unsafe { pam_setcred(self.handle, PAM_REINITIALIZE_CRED) };
        self.done(code)
    }

    /// Closes the session if one is open, once: 0 if there was none.
    #[allow(unsafe_code)]
    pub(crate) fn close_session(&mut self) -> c_int {
        if !std::mem::take(&mut self.session) {
            return 0;
        }
        // SAFETY (U2): as above.
        let code = unsafe { pam_close_session(self.handle, PAM_SILENT) };
        self.done(code)
    }

    /// Deletes the credentials if they were established, once: 0 if there were none.
    #[allow(unsafe_code)]
    pub(crate) fn delete_credentials(&mut self) -> c_int {
        if !std::mem::take(&mut self.credentials) {
            return 0;
        }
        // SAFETY (U2): as above.
        let code = unsafe { pam_setcred(self.handle, PAM_DELETE_CRED | PAM_SILENT) };
        self.done(code)
    }

    /// Sets `NAME=value` in the environment PAM keeps for the session, which modules read.
    #[allow(unsafe_code)]
    pub(crate) fn set_env(&mut self, name: &EnvName, value: &EnvValue) -> c_int {
        // A checked name and value have no NUL; if one had, nothing is given to PAM.
        let Ok(entry) = CString::new(format!("{}={}", name.as_str(), value.as_str())) else {
            return self.done(PAM_BUF_ERR);
        };
        // SAFETY (U2): the handle is live; `entry` outlives the call and `pam_putenv` copies it.
        let code = unsafe { pam_putenv(self.handle, entry.as_ptr()) };
        self.done(code)
    }

    #[allow(unsafe_code)]
    pub(crate) fn set_tty(&mut self, tty: &TtyName) -> c_int {
        let Some(tty) = tty.to_c_string() else {
            return self.done(PAM_BUF_ERR);
        };
        // SAFETY (U2): the handle is live; `tty` outlives the call and `pam_set_item` copies it.
        let code = unsafe { pam_set_item(self.handle, PAM_TTY, tty.as_ptr().cast::<c_void>()) };
        self.done(code)
    }

    /// The environment PAM built, copied, and what PAM handed over wiped and freed.
    #[allow(unsafe_code)]
    pub(crate) fn env(&self) -> Result<Vec<EnvVar>, Failure> {
        // SAFETY (U2): the handle is live.
        let list = unsafe { pam_getenvlist(self.handle) };
        if list.is_null() {
            return Err(Failure::unavailable(PAM_BUF_ERR));
        }
        // SAFETY (U9): `list` is what `pam_getenvlist` returned, and is not used again.
        unsafe { envlist::take(list, free_with_libc) }
    }

    /// The user PAM says is logging in, which a module may have changed from the one typed.
    #[allow(unsafe_code)]
    pub(crate) fn user(&self) -> Result<UserName, Failure> {
        let mut item: *const c_void = ptr::null();
        // SAFETY (U8, U2): the handle is live and `item` can be written.
        let code = unsafe { pam_get_item(self.handle, PAM_USER, &mut item) };
        Failure::check(Step::Session, code)?;
        let unusable = || Failure::unavailable(PAM_SYSTEM_ERR);
        if item.is_null() {
            return Err(unusable());
        }
        // SAFETY (U8): `PAM_USER` is a NUL-terminated string inside the handle, valid until the
        // next call of PAM; it is copied into a `UserName` here, before any.
        let text = unsafe { CStr::from_ptr(item.cast::<c_char>()) };
        text.to_str()
            .ok()
            .and_then(|name| UserName::new(name).ok())
            .ok_or_else(unusable)
    }
}

impl Drop for Raw {
    #[allow(unsafe_code)]
    fn drop(&mut self) {
        // What was opened is closed, in this order, whatever the way out.
        self.close_session();
        self.delete_credentials();
        // SAFETY (U10): the handle is live and this is the only place that ends it, and the drop
        // runs once. The box of the conversation is freed after `pam_end`, because modules may
        // still be cleaning up, and it was made by `start_with` and is freed nowhere else.
        unsafe {
            pam_end(self.handle, self.last);
            drop(Box::from_raw(self.conversation));
        }
    }
}

#[cfg(test)]
mod tests;
