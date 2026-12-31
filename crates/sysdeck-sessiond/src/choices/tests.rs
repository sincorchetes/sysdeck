use std::path::PathBuf;

use sysdeck_testutil::TempDir;

use super::*;

const SUSPEND_ON_LID: &str = "[session_power.battery]\nlid = \"suspend\"\n";
const POWER_OFF_ON_LID: &str = "[session_power.battery]\nlid = \"power-off\"\n";

struct Files {
    _folder: TempDir,
    user: PathBuf,
    base: PathBuf,
}

fn files() -> Files {
    let folder = TempDir::new("choices");
    let user = folder.path().join("config.toml");
    let base = folder.path().join("default.toml");
    Files {
        _folder: folder,
        user,
        base,
    }
}

fn choices(files: &Files) -> Choices {
    let store = Store::at(files.user.clone()).with_base(files.base.clone());
    Choices::over(Some(store), Some(5))
}

fn lid(power: &SessionPower) -> Option<&str> {
    power.battery.lid.as_deref()
}

#[test]
fn the_first_answer_is_news_and_the_same_file_again_is_not() {
    let files = files();
    fs::write(&files.user, SUSPEND_ON_LID).unwrap();
    let mut choices = choices(&files);

    let (power, changed) = choices.now();
    assert!(changed);
    assert_eq!(lid(&power), Some("suspend"));
    assert_eq!(power.battery.lock_minutes, Some(5));

    let (power, changed) = choices.now();
    assert!(!changed);
    assert_eq!(lid(&power), Some("suspend"));
}

#[test]
fn a_file_put_in_place_of_the_old_one_is_read_again() {
    let files = files();
    fs::write(&files.user, SUSPEND_ON_LID).unwrap();
    let mut choices = choices(&files);
    choices.now();

    // As the panel writes it: a new file renamed over the old one, of the same length.
    let next = files.user.with_extension("new");
    let text = SUSPEND_ON_LID.replace("suspend", "nothing");
    assert_eq!(text.len(), SUSPEND_ON_LID.len());
    fs::write(&next, text).unwrap();
    fs::rename(&next, &files.user).unwrap();

    let (power, changed) = choices.now();
    assert!(changed);
    assert_eq!(lid(&power), Some("nothing"));
}

#[test]
fn a_change_of_the_default_under_it_is_read_too() {
    let files = files();
    let mut choices = choices(&files);
    assert_eq!(lid(&choices.now().0), None);

    fs::write(&files.base, POWER_OFF_ON_LID).unwrap();

    let (power, changed) = choices.now();
    assert!(changed);
    assert_eq!(lid(&power), Some("power-off"));
}

#[test]
fn a_file_written_again_with_the_same_choices_is_no_news() {
    let files = files();
    fs::write(&files.user, SUSPEND_ON_LID).unwrap();
    let mut choices = choices(&files);
    choices.now();

    fs::write(&files.user, format!("# kept\n{SUSPEND_ON_LID}")).unwrap();

    assert!(!choices.now().1);
}

#[test]
fn with_no_home_the_defaults_are_given_once_as_news() {
    let mut choices = Choices::over(None, None);
    assert_eq!(choices.now(), (SessionPower::default(), true));
    assert_eq!(choices.now(), (SessionPower::default(), false));
}
