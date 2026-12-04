//! How installing a package file ended, told so that only a missing signature can be passed
//! over.

use sysdeck_packagekit::{Collected, Exit, wants_untrusted};

use crate::rpm;

/// What libdnf says of any rpm whose signature check fails, unsigned ones included.
const DNF_REFUSAL: &str = "could not be verified";

pub fn marked(mut done: Collected, path: &str) -> Collected {
    let refused = done
        .error
        .as_ref()
        .is_some_and(|(_, words)| words.contains(DNF_REFUSAL));
    // For an rpm the file decides: a signature that is there is never passed over.
    let pass = if path.ends_with(".rpm") {
        done.exit != Exit::Success && (refused || wants_untrusted(&done)) && rpm::unsigned(path)
    } else {
        wants_untrusted(&done)
    };
    if pass {
        done.exit = Exit::NeedUntrusted;
    } else if done.exit == Exit::NeedUntrusted {
        done.exit = Exit::Failed;
    }
    done
}

#[cfg(test)]
mod tests {
    use sysdeck_packagekit::Restart;

    use super::*;

    fn failed(words: &str) -> Collected {
        Collected {
            packages: vec![],
            details: vec![],
            updates: vec![],
            repos: vec![],
            restart: Restart::None,
            error: Some((30, words.to_owned())),
            exit: Exit::Failed,
        }
    }

    #[test]
    fn dnfs_refusal_is_passed_over_only_for_an_rpm_with_no_signature() {
        let file = std::env::temp_dir().join(format!("sysdeck-u-{}.rpm", std::process::id()));
        let path = file.to_str().unwrap();
        let mut bytes = vec![0xed, 0xab, 0xee, 0xdb];
        bytes.resize(96, 0);
        bytes.extend([0x8e, 0xad, 0xe8, 0x01, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0]);
        bytes.extend([0; 16]);
        let refusal = "/a.rpm could not be verified.\nSIGNATURE: NOT OK";
        for (tag, exit) in [(273_u32, Exit::NeedUntrusted), (268, Exit::Failed)] {
            bytes[112..116].copy_from_slice(&tag.to_be_bytes());
            std::fs::write(&file, &bytes).unwrap();
            assert_eq!(marked(failed(refusal), path).exit, exit, "{tag}");
            assert_eq!(marked(failed("no space left"), path).exit, Exit::Failed);
        }
        std::fs::remove_file(&file).unwrap();
        assert_eq!(marked(failed(refusal), "/a.deb").exit, Exit::Failed);
    }
}
