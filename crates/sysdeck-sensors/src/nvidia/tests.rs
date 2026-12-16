use super::*;

fn card() -> Card {
    Card {
        pci: "0000:01:00.0".into(),
        name: "RTX 4070".into(),
        temperature: Some(61.0),
        fan_percent: Some(40.0),
        power_watts: Some(95.5),
        graphics_mhz: Some(2100.0),
        memory_mhz: Some(10500.0),
        busy_percent: Some(88.0),
        vram_percent: Some(35.0),
    }
}

#[test]
fn nvml_gives_a_card_its_sensors_under_its_place_on_the_bus() {
    let found = sensors(&[card()]);
    assert_eq!(found.len(), 7);
    assert!(
        found
            .iter()
            .all(|s| s.chip == "NVIDIA GPU 0000:01:00.0 (RTX 4070)")
    );
    let temp = found
        .iter()
        .find(|s| s.id == "nvml/0000:01:00.0/temp")
        .unwrap();
    assert_eq!((temp.kind, temp.value), (Kind::Temperature, 61.0));
    assert_eq!(
        found
            .iter()
            .find(|s| s.id.ends_with("/power"))
            .unwrap()
            .value,
        95.5
    );
}

#[test]
fn what_the_card_cannot_say_is_left_out_and_so_are_numbers_that_cannot_be_right() {
    let mut odd = card();
    odd.fan_percent = None;
    odd.power_watts = Some(f64::NAN);
    odd.temperature = Some(-3.0);
    let ids: Vec<String> = sensors(&[odd]).into_iter().map(|s| s.id).collect();
    assert!(
        !ids.iter()
            .any(|i| i.ends_with("/fan") || i.ends_with("/power") || i.ends_with("/temp")),
        "{ids:?}"
    );
    assert_eq!(ids.len(), 4);
}

#[test]
fn the_name_of_the_card_is_cleaned_and_no_more_than_sixteen_cards_are_taken() {
    let mut named = card();
    named.name = "RTX\u{1b}[2J".into();
    assert!(sensors(&[named])[0].chip.contains("RTX?[2J"));
    let many: Vec<Card> = (0..40)
        .map(|n| Card {
            pci: format!("0000:{n:02x}:00.0"),
            ..card()
        })
        .collect();
    assert_eq!(sensors(&many).len(), 16 * 7);
}

#[test]
fn the_bus_id_of_nvml_becomes_the_address_of_sys() {
    assert_eq!(
        pci_address("00000000:01:00.0").as_deref(),
        Some("0000:01:00.0")
    );
    assert_eq!(pci_address("0000:0A:00.0").as_deref(), Some("0000:0a:00.0"));
    for bad in ["", "01:00.0", "00000000:zz:00.0", "00000000:01:00.0\n"] {
        assert_eq!(pci_address(bad), None, "{bad:?}");
    }
}

#[test]
fn nothing_is_tried_unless_the_module_of_the_driver_is_loaded() {
    let dir = std::env::temp_dir().join(format!("sysdeck-nvidia-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    assert!(open(&dir).is_none(), "no module/nvidia");
    let _ = std::fs::remove_dir_all(dir);
}

/// On a machine with the NVIDIA module loaded the card is read; elsewhere nothing is shown.
#[test]
fn the_real_machine_is_read_without_trouble() {
    let loaded = Path::new("/sys/module/nvidia").exists();
    let reader = open(Path::new("/sys"));
    if loaded && Path::new("/run/opengl-driver/lib/libnvidia-ml.so.1").exists() {
        assert!(!reader.expect("NVML answers").read(&[]).is_empty());
    }
}
