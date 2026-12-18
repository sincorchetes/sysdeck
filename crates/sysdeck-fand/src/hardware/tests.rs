use std::os::unix::fs::symlink;

use sysdeck_testutil::TempDir;

use super::*;

struct Rig {
    sys: PathBuf,
    run: PathBuf,
    /// Removes everything when the test ends.
    _dir: TempDir,
}

const FAN: &str = "nct6775:nct6775.656:1";

impl Rig {
    fn new(enable: &str) -> Self {
        let dir = TempDir::new("fand");
        let base = dir.path().to_owned();
        let chip = base.join("sys/class/hwmon/hwmon3");
        fs::create_dir_all(&chip).unwrap();
        fs::write(chip.join("name"), "nct6775\n").unwrap();
        symlink("../../../devices/platform/nct6775.656", chip.join("device")).unwrap();
        fs::write(chip.join("pwm1"), "128").unwrap();
        fs::write(chip.join("pwm1_enable"), enable).unwrap();
        Self {
            sys: base.join("sys"),
            run: base.join("run"),
            _dir: dir,
        }
    }

    fn kernel(&self) -> Kernel {
        Kernel::at(self.sys.clone(), self.run.clone())
    }

    fn read(&self, file: &str) -> String {
        fs::read_to_string(self.sys.join("class/hwmon/hwmon3").join(file))
            .unwrap()
            .trim()
            .to_owned()
    }
}

#[test]
fn holding_a_fan_takes_it_by_hand_and_sets_the_speed() {
    let rig = Rig::new("5");
    rig.kernel().apply(FAN, Control::Manual(50)).unwrap();
    assert_eq!(
        (rig.read("pwm1_enable").as_str(), rig.read("pwm1").as_str()),
        ("1", "128")
    );
    rig.kernel().apply(FAN, Control::Manual(100)).unwrap();
    assert_eq!(rig.read("pwm1"), "255");
}

#[test]
fn giving_it_back_restores_what_the_chip_was_doing_even_for_a_service_that_was_restarted() {
    let rig = Rig::new("5");
    rig.kernel().apply(FAN, Control::Manual(50)).unwrap();
    assert_eq!(rig.kernel().taken(), [FAN]);
    // A new Kernel is a new process: what was before is in the memory folder.
    rig.kernel().apply(FAN, Control::Automatic).unwrap();
    assert_eq!(rig.read("pwm1_enable"), "5");
    assert!(rig.kernel().taken().is_empty());
}

#[test]
fn what_was_before_is_remembered_once_so_a_second_hold_does_not_forget_it() {
    let rig = Rig::new("5");
    rig.kernel().apply(FAN, Control::Manual(40)).unwrap();
    rig.kernel().apply(FAN, Control::Manual(60)).unwrap();
    rig.kernel().apply(FAN, Control::Automatic).unwrap();
    assert_eq!(
        rig.read("pwm1_enable"),
        "5",
        "not 1, which is what the first hold wrote"
    );
}

#[test]
fn a_memory_made_by_a_request_that_came_first_is_kept_and_nothing_planted_is_written_through() {
    let rig = Rig::new("5");
    let kernel = rig.kernel();
    fs::create_dir_all(&rig.run).unwrap();
    let elsewhere = rig.run.join("elsewhere");
    fs::write(&elsewhere, "keep").unwrap();
    let memory = kernel.remembered(FAN);
    symlink(&elsewhere, &memory).unwrap();
    kernel.apply(FAN, Control::Manual(50)).unwrap();
    assert_eq!(fs::read_to_string(&elsewhere).unwrap(), "keep");
    // The one that was there first stays, as the first of two requests that cross would.
    let first = Rig::new("5");
    first
        .kernel()
        .remember(FAN, &first.sys.join("class/hwmon/hwmon3/pwm1_enable"))
        .unwrap();
    fs::write(first.kernel().remembered(FAN), "7").unwrap();
    first.kernel().apply(FAN, Control::Manual(50)).unwrap();
    first.kernel().apply(FAN, Control::Automatic).unwrap();
    assert_eq!(first.read("pwm1_enable"), "7");
}

#[test]
fn a_fan_that_was_already_by_hand_goes_back_to_the_chips_own_control() {
    let rig = Rig::new("1");
    rig.kernel().apply(FAN, Control::Manual(50)).unwrap();
    rig.kernel().apply(FAN, Control::Automatic).unwrap();
    assert_eq!(rig.read("pwm1_enable"), "2");
}

#[test]
fn giving_back_a_fan_that_was_never_taken_still_hands_it_to_the_chip() {
    let rig = Rig::new("1");
    rig.kernel().apply(FAN, Control::Automatic).unwrap();
    assert_eq!(rig.read("pwm1_enable"), "2");
}

#[test]
fn a_fan_that_does_not_exist_is_an_error_and_nothing_is_created() {
    let rig = Rig::new("5");
    assert!(
        rig.kernel()
            .apply("nct6775:nct6775.656:9", Control::Manual(50))
            .is_err()
    );
    assert!(
        rig.kernel()
            .apply("../../etc/passwd", Control::Automatic)
            .is_err()
    );
    assert!(
        !rig.run.exists(),
        "no memory was made for a fan that is not there"
    );
}

#[test]
fn the_fans_and_the_heat_are_read_from_the_same_tree() {
    let rig = Rig::new("5");
    fs::write(rig.sys.join("class/hwmon/hwmon3/temp1_input"), "70000").unwrap();
    assert_eq!(rig.kernel().fans().len(), 1);
    assert_eq!(rig.kernel().hottest(), Some(70.0));
}
