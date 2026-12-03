use super::*;

#[test]
fn a_distribution_gets_its_logo_and_any_other_the_penguin() {
    assert_eq!(of("nixos"), NIXOS);
    assert_eq!(of("arch"), ARCH);
    assert_eq!(of("cachyos"), ARCH);
    assert_eq!(of("debian"), DEBIAN);
    assert_eq!(of("fedora"), FEDORA);
    assert_eq!(of("opensuse-tumbleweed"), SUSE);
    assert_eq!(of("something-new"), TUX);
    assert_eq!(of(""), TUX);
}

#[test]
fn every_logo_is_plain_ascii_and_small_enough_for_a_narrow_terminal() {
    for logo in [TUX, NIXOS, ARCH, DEBIAN, UBUNTU, FEDORA, SUSE] {
        assert!(logo.len() <= 8, "{logo:?}");
        for line in logo {
            assert!(line.is_ascii(), "{line:?}");
            assert!(line.chars().count() <= 20, "{line:?}");
        }
    }
}
