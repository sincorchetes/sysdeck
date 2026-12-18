use std::sync::{Arc, Mutex};

use sysdeck_core::printing_settings::PrintingSettings;
use sysdeck_owners::Everyone;

use super::tests::{Nobody, name, rig_reading};
use crate::settings::Settings;

struct Chosen(Mutex<bool>);

impl Settings for Chosen {
    fn current(&self) -> PrintingSettings {
        PrintingSettings {
            show_titles: Some(*self.0.lock().unwrap()),
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn reload_makes_the_service_read_what_the_user_chose() {
    let source = Arc::new(Chosen(Mutex::new(false)));
    let rig = rig_reading(Arc::new(Everyone), source.clone()).await;
    assert!(!rig.titles.shown());
    *source.0.lock().unwrap() = true;
    rig.client.call::<_, _, ()>("Reload", &()).await.unwrap();
    assert!(rig.titles.shown());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_program_that_is_not_an_owner_cannot_make_it_read_again() {
    let source = Arc::new(Chosen(Mutex::new(false)));
    let rig = rig_reading(Arc::new(Nobody), source.clone()).await;
    *source.0.lock().unwrap() = true;
    let error = rig
        .client
        .call::<_, _, ()>("Reload", &())
        .await
        .unwrap_err();
    assert_eq!(name(&error), "org.sysdeck.Printing1.Error.NotOwner");
    assert!(!rig.titles.shown());
}
