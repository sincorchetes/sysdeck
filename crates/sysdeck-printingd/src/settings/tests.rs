use std::sync::Mutex;

use super::*;

struct Chosen(Mutex<Option<bool>>);

impl Settings for Chosen {
    fn current(&self) -> PrintingSettings {
        PrintingSettings {
            show_titles: *self.0.lock().unwrap(),
        }
    }
}

#[test]
fn nothing_chosen_hides_the_titles() {
    assert!(!Choices::new(Arc::new(Defaults)).titles().shown());
}

#[test]
fn a_service_starts_with_what_the_user_chose() {
    let choices = Choices::new(Arc::new(Chosen(Mutex::new(Some(true)))));
    assert!(choices.titles().shown());
}

#[test]
fn reload_reads_the_choice_again_for_everyone_holding_the_flag() {
    let source = Arc::new(Chosen(Mutex::new(None)));
    let choices = Choices::new(source.clone());
    let held = choices.titles();
    assert!(!held.shown());
    *source.0.lock().unwrap() = Some(true);
    choices.reload();
    assert!(held.shown());
    *source.0.lock().unwrap() = Some(false);
    choices.reload();
    assert!(!held.shown());
}

#[test]
fn the_file_is_read_and_a_missing_one_is_the_default() {
    let folder =
        std::env::temp_dir().join(format!("sysdeck-print-settings-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("config.toml");
    std::fs::write(&path, "[printing]\nshow_titles = true\n").unwrap();
    let read = from_store(Some(Store::at(path)));
    std::fs::remove_dir_all(&folder).unwrap();
    assert!(read.show_titles());
    assert_eq!(from_store(None), PrintingSettings::default());
}
