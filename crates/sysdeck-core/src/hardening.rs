//! What a program that handles a password does to keep its memory to itself: no core dump, and
//! not traceable by other processes of the same user. Both are safe calls of `rustix`; there is
//! no `mlock`, because that is `unsafe` territory we do not enter.

use rustix::process::{DumpableBehavior, Resource, Rlimit, set_dumpable_behavior, setrlimit};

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
