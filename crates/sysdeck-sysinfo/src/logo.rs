//! The logos of a few distributions, as text. They are a small fixed set picked by the `ID` of
//! `os-release`: no image is read, so nothing from the machine ever reaches the screen as a
//! logo. Any other distribution gets the penguin. They are drawn in the accent color of the
//! palette, as a panel holds no color of its own.

const TUX: &[&str] = &[
    r"    .--.    ",
    r"   |o_o |   ",
    r"   |:_/ |   ",
    r"  //   \ \  ",
    r" (|     | ) ",
    r"/'\_   _/`\ ",
    r"\___)=(___/ ",
];

const NIXOS: &[&str] = &[
    r"  \\  \\ //  ",
    r" ==\\__\\/ // ",
    r"   //   \\// ",
    r"==//     //==",
    r" //\\___//   ",
    r"// /\\  \\== ",
    r"  // \\  \\  ",
];

const ARCH: &[&str] = &[
    r"      /\      ",
    r"     /  \     ",
    r"    /    \    ",
    r"   /  ,,  \   ",
    r"  /  |  |  \  ",
    r" /_-''    ''-_\ ",
];

const DEBIAN: &[&str] = &[
    r"   _____    ",
    r"  /  __ \   ",
    r" |  /    |  ",
    r" |  \___-   ",
    r" -_         ",
    r"   --_      ",
];

const UBUNTU: &[&str] = &[
    r"       _    ",
    r"   ---(_)   ",
    r" _/  ---  \ ",
    r"(_) |   |   ",
    r"  \  --- _/ ",
    r"     ---(_) ",
];

const FEDORA: &[&str] = &[
    r"     _____   ",
    r"    /   __)\ ",
    r"    |  /  \ \",
    r" ___|  |__/ /",
    r"/ (_    _)_/ ",
    r"\ \__/  |    ",
    r" \(_____/    ",
];

const SUSE: &[&str] = &[
    r"  _______    ",
    r"__|   __ \   ",
    r"     / .\ \  ",
    r"     \__/ |  ",
    r"   _______|  ",
    r"   \_______  ",
    r"__________/  ",
];

/// The logo for an `ID` of `os-release`, in lines.
pub fn of(id: &str) -> &'static [&'static str] {
    match id {
        "nixos" => NIXOS,
        "arch" | "archarm" | "manjaro" | "endeavouros" | "cachyos" => ARCH,
        "debian" | "raspbian" => DEBIAN,
        "ubuntu" | "linuxmint" | "pop" => UBUNTU,
        "fedora" | "rhel" | "centos" | "rocky" | "almalinux" => FEDORA,
        id if id.starts_with("opensuse") || id == "sles" => SUSE,
        _ => TUX,
    }
}

#[cfg(test)]
mod tests;
