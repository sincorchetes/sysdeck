use super::*;

fn rows(n: usize) -> Vec<Row> {
    (0..n)
        .map(|at| (1000 + at as u64, format!("entry {at}"), false))
        .collect()
}

fn labels(root: &Entry) -> Vec<String> {
    root.children.iter().map(|e| e.label.clone()).collect()
}

#[test]
fn the_menu_lists_the_entries_then_pause_and_clear() {
    rust_i18n::set_locale("en-US");
    let (root, pins) = build(&rows(3), false);
    assert_eq!(
        labels(&root),
        [
            "entry 0",
            "entry 1",
            "entry 2",
            "",
            "Pause",
            "Clear the history"
        ]
    );
    assert_eq!(
        pins,
        Pins::Names(vec!["1000".into(), "1001".into(), "1002".into()])
    );
    assert_eq!(root.children[0].id, 100);
    assert_eq!(root.children[2].id, 102);
}

#[test]
fn a_paused_history_offers_to_resume_and_an_empty_one_says_so_and_cannot_be_cleared() {
    rust_i18n::set_locale("en-US");
    let (root, _) = build(&[], true);
    assert_eq!(
        labels(&root),
        ["The history is empty", "", "Resume", "Clear the history"]
    );
    assert!(!root.children[0].enabled);
    let clear = root.children.iter().find(|e| e.id == CLEAR).unwrap();
    assert!(!clear.enabled);
    let (full, _) = build(&rows(1), false);
    assert!(
        full.children
            .iter()
            .find(|e| e.id == CLEAR)
            .unwrap()
            .enabled
    );
}

#[test]
fn a_long_label_is_cut_and_an_image_is_listed_as_it_is() {
    let long = ("x".repeat(200), false);
    let rows = vec![
        (1, long.0.clone(), long.1),
        (2, "IMAGE 10×10".to_owned(), true),
    ];
    let (root, _) = build(&rows, false);
    assert_eq!(root.children[0].label.chars().count(), 48);
    assert_eq!(root.children[1].label, "IMAGE 10×10");
}

#[test]
fn at_least_ten_entries_are_shown() {
    const { assert!(sysdeck_core::clipboard_settings::LEAST_SHOWN >= 10) };
}

#[test]
fn an_entry_is_found_by_the_id_it_was_seen_with_and_nothing_else_is_an_entry() {
    let pins = Pins::Names(vec!["7".into(), "9".into()]);
    assert_eq!(action_of(100, &pins), Some(Action::Select(7)));
    assert_eq!(action_of(101, &pins), Some(Action::Select(9)));
    assert_eq!(action_of(102, &pins), None);
    assert_eq!(action_of(99, &pins), None);
    assert_eq!(action_of(-1, &pins), None);
    assert_eq!(action_of(i32::MIN, &pins), None);
    assert_eq!(action_of(100, &Pins::None), None);
    assert_eq!(
        action_of(100, &Pins::Names(vec!["not a number".into()])),
        None
    );
    assert_eq!(action_of(PAUSE, &Pins::None), Some(Action::TogglePause));
    assert_eq!(action_of(CLEAR, &Pins::None), Some(Action::Clear));
}

#[test]
fn an_id_that_is_not_an_entry_does_nothing() {
    assert!(!click(0, &Pins::None));
    assert!(!click(500, &Pins::Names(vec![])));
}

mod on_a_bus {
    use std::sync::{Arc, Mutex};

    use sysdeck_clipboardd::{
        history::{Content, History, Limits},
        put::Put,
        service::{NAME, PATH, Service},
    };
    use sysdeck_owners::Everyone;
    use sysdeck_testutil::PrivateBus;
    use zeroize::Zeroizing;

    use super::*;

    #[derive(Default)]
    struct Offered(Mutex<Vec<Content>>);

    impl Put for Offered {
        fn put(&self, content: &Content) -> Result<(), String> {
            self.0.lock().unwrap().push(content.clone());
            Ok(())
        }
    }

    struct Rig {
        bus: PrivateBus,
        _server: Connection,
        history: Arc<Mutex<History>>,
        offered: Arc<Offered>,
    }

    async fn rig() -> Rig {
        let bus = PrivateBus::start();
        let history = Arc::new(Mutex::new(History::new(Limits::default())));
        let offered = Arc::new(Offered::default());
        let server = bus.connect().await;
        server
            .object_server()
            .at(
                PATH,
                Service::new(history.clone(), Arc::new(Everyone), offered.clone()),
            )
            .await
            .unwrap();
        server.request_name(NAME).await.unwrap();
        Rig {
            bus,
            _server: server,
            history,
            offered,
        }
    }

    fn copy(rig: &Rig, text: &str) {
        rig.history
            .lock()
            .unwrap()
            .offer(Content::Text(Zeroizing::new(text.to_owned())));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_menu_is_built_from_what_the_history_has() {
        rust_i18n::set_locale("en-US");
        let rig = rig().await;
        for n in 0..12 {
            copy(&rig, &format!("copy {n}"));
        }
        let (root, pins) = read_on(&rig.bus.connect().await, 10).await.unwrap();
        let entries = root.children.iter().filter(|e| e.id >= 100).count();
        assert_eq!(entries, 10);
        assert_eq!(root.children[0].label, "copy 11");
        assert!(matches!(pins, Pins::Names(ids) if ids.len() == 10));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_service_that_is_not_there_has_no_menu() {
        let bus = PrivateBus::start();
        assert!(read_on(&bus.connect().await, 10).await.is_none());
        assert!(!click_on(&bus.connect().await, PAUSE, &Pins::None).await);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn choosing_an_entry_puts_it_back_and_a_stale_one_does_nothing() {
        let rig = rig().await;
        copy(&rig, "first");
        copy(&rig, "second");
        let connection = rig.bus.connect().await;
        let (_, pins) = read_on(&connection, 10).await.unwrap();
        assert!(click_on(&connection, 101, &pins).await);
        assert_eq!(
            rig.offered.0.lock().unwrap().as_slice(),
            [Content::Text(Zeroizing::new("first".to_owned()))]
        );
        rig.history.lock().unwrap().clear();
        assert!(!click_on(&connection, 100, &pins).await, "its id is gone");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn pause_toggles_and_clear_empties() {
        let rig = rig().await;
        copy(&rig, "x");
        let connection = rig.bus.connect().await;
        assert!(click_on(&connection, PAUSE, &Pins::None).await);
        assert!(rig.history.lock().unwrap().is_paused());
        assert!(click_on(&connection, PAUSE, &Pins::None).await);
        assert!(!rig.history.lock().unwrap().is_paused());
        assert!(click_on(&connection, CLEAR, &Pins::None).await);
        assert!(rig.history.lock().unwrap().is_empty());
    }
}
