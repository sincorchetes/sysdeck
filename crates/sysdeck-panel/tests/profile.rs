//! The profile in use is global to the process, so this test has a process of its own: no
//! other test is drawing while it changes.

use sysdeck_panel::palette::{self, Profile};

#[test]
fn the_colors_follow_the_profile_in_use_and_it_can_be_put_back() {
    assert_eq!(palette::profile(), Profile::Mocha);
    palette::use_profile(Profile::Latte);
    assert_eq!(palette::profile(), Profile::Latte);
    assert_eq!(palette::base(), Profile::Latte.colors().base);
    palette::use_profile(Profile::default());
    assert_eq!(palette::accent(), Profile::Mocha.colors().accent);
}
