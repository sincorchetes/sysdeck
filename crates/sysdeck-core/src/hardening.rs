//! What a program that handles a password does to keep its memory to itself: no core dump, and
//! not traceable by other processes of the same user. Both are safe calls of `rustix`; there is
//! no `mlock`, because that is `unsafe` territory we do not enter.

use std::sync::OnceLock;

use rustix::process::{
    DumpableBehavior, Pid, Resource, Rlimit, getrlimit, prlimit, set_dumpable_behavior, setrlimit,
};

/// Turns core files off and refuses a debugger. If the system refuses either, it is said, with
/// the name of `program`, and the program goes on: a lock screen or a password window that does
/// not run protects nothing.
pub fn keep_memory_private(program: &str) {
    if let Err(error) = refuse() {
        eprintln!("{program}: the memory is not protected as it should be: {error}");
    }
}

/// The two steps, for the callers that want to know.
pub fn refuse() -> Result<(), rustix::io::Errno> {
    let none = Rlimit {
        current: Some(0),
        maximum: Some(0),
    };
    setrlimit(Resource::Core, none)?;
    set_dumpable_behavior(DumpableBehavior::NotDumpable)
}

/// Leaves the terminal that the program was started on, by beginning a session of its own: for a
/// program that draws a window and has no use for a terminal of control. Started by the kiosk,
/// the window of the login screen had `tty1` as its terminal, whose `/dev/tty` reaches the console
/// of the machine (finding A-42 of the audit of 2026-12-29). If it cannot (it leads its group
/// already), that is said and it goes on.
pub fn leave_the_terminal(program: &str) {
    if let Err(error) = rustix::process::setsid() {
        eprintln!("{program}: the terminal that started it is still its own: {error}");
    }
}

/// The limit of a core file that the program had before `leave_no_core_file`, for the programs
/// it starts that are not its own.
static BEFORE: OnceLock<Rlimit> = OnceLock::new();

/// Makes a crash of this program leave no core file, **and nothing else**: for the programs that
/// show and take secrets but that the services of the session must still be able to tell
/// (`sysdeck`, `sysdeck-window`). A program whose memory is private (`keep_memory_private`)
/// cannot be told by the probes (`sysdeck-owners`), so it would have to say that it is there to
/// each service before it hid, and a service that started again later would not know it until
/// the program was started again. This keeps what a crash would write to the disk from holding
/// a secret, and leaves the program as easy to tell as it was. It does not keep another process
/// of the same user from reading the memory where the system lets it (`ptrace_scope`).
///
/// Only the soft limit is lowered, so that it can be given back to what the program starts for
/// the user (`give_back_core_limit`): a shell in the Terminal is not ours to restrict.
pub fn leave_no_core_file(program: &str) {
    let before = getrlimit(Resource::Core);
    let lowered = Rlimit {
        current: Some(0),
        maximum: before.maximum,
    };
    match setrlimit(Resource::Core, lowered) {
        Ok(()) => {
            let _ = BEFORE.set(before);
        }
        Err(error) => eprintln!("{program}: a crash may leave a core file: {error}"),
    }
}

/// Gives the process `pid`, which this program just started for the user, the limit of a core
/// file that this program had before it lowered its own. Nothing if it never lowered it, and
/// nothing is said if the process is already gone.
pub fn give_back_core_limit(pid: u32) {
    let (Some(before), Some(pid)) = (
        BEFORE.get(),
        i32::try_from(pid).ok().and_then(Pid::from_raw),
    ) else {
        return;
    };
    let _ = prlimit(Some(pid), Resource::Core, *before);
}

#[cfg(test)]
mod tests {
    use rustix::process::{dumpable_behavior, getrlimit};

    use super::*;

    #[test]
    fn nothing_is_dumped_and_the_process_cannot_be_traced() {
        refuse().unwrap();
        let core = getrlimit(Resource::Core);
        assert_eq!((core.current, core.maximum), (Some(0), Some(0)));
        assert_eq!(dumpable_behavior().unwrap(), DumpableBehavior::NotDumpable);
        keep_memory_private("a test");
    }
}
