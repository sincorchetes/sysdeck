//! The entries of GRUB's menu, when its configuration can be read (some distributions keep it
//! for root). Entries of submenus are named `submenu>entry`, as `grub-reboot` takes them.

use std::{fs::File, io::Read, path::Path};

use crate::efi::clean;

const MAX_FILE: u64 = 512 * 1024;
const MAX_ENTRIES: usize = 128;

/// The title of a `menuentry` or `submenu` line: its first quoted word.
fn title(rest: &str) -> Option<String> {
    let rest = rest.trim_start();
    let quote = rest.chars().next().filter(|c| matches!(c, '\'' | '"'))?;
    let (title, _) = rest.get(1..)?.split_once(quote)?;
    Some(clean(title.chars()))
}

fn parse(text: &str) -> Vec<String> {
    let mut entries = Vec::new();
    // What each open brace is: the title of a submenu, or nothing.
    let mut open: Vec<Option<String>> = Vec::new();
    for line in text.lines().map(str::trim) {
        let submenu = line.strip_prefix("submenu ").and_then(title);
        if let Some(name) = line.strip_prefix("menuentry ").and_then(title) {
            let mut path: Vec<_> = open.iter().flatten().cloned().collect();
            path.push(name);
            entries.push(path.join(">"));
        }
        if line.ends_with('{') {
            open.push(submenu);
        } else if line == "}" {
            open.pop();
        }
        if entries.len() == MAX_ENTRIES || open.len() > 16 {
            break;
        }
    }
    entries
}

pub fn entries(root: &Path) -> Vec<String> {
    ["boot/grub2/grub.cfg", "boot/grub/grub.cfg"]
        .iter()
        .find_map(|path| {
            let path = root.join(path);
            if !path.metadata().ok()?.is_file() {
                return None;
            }
            let mut text = Vec::new();
            File::open(path)
                .ok()?
                .take(MAX_FILE)
                .read_to_end(&mut text)
                .ok()?;
            Some(parse(&String::from_utf8_lossy(&text)))
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONFIG: &str = r#"
if [ -s $prefix/grubenv ]; then
  load_env
fi
function savedefault {
  save_env saved_entry
}
menuentry 'Debian GNU/Linux' --class debian $menuentry_id_option 'gnulinux' {
    linux /vmlinuz
}
submenu 'Advanced options' $menuentry_id_option 'advanced' {
    menuentry 'Debian, with Linux 6.12' {
        linux /vmlinuz
    }
}
menuentry "UEFI Firmware Settings" {
    fwsetup
}
"#;

    #[test]
    fn entries_and_those_inside_submenus_are_named_as_grub_takes_them() {
        assert_eq!(
            parse(CONFIG),
            [
                "Debian GNU/Linux",
                "Advanced options>Debian, with Linux 6.12",
                "UEFI Firmware Settings"
            ]
        );
    }

    #[test]
    fn a_broken_file_does_not_panic_or_grow_without_end() {
        assert!(parse("menuentry {\n}\n}\n}\nsubmenu 'x {\n").is_empty());
        assert!(parse(&"submenu 'a' {\n".repeat(100)).is_empty());
        let many = "menuentry 'a' {\n}\n".repeat(500);
        assert_eq!(parse(&many).len(), MAX_ENTRIES);
    }
}
