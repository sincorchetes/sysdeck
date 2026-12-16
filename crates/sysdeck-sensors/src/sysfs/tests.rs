use super::*;
use crate::tree::Tree;

fn find<'a>(snapshot: &'a Snapshot, id: &str) -> &'a Sensor {
    snapshot
        .sensors
        .iter()
        .find(|s| s.id == id)
        .unwrap_or_else(|| panic!("{id}"))
}

#[test]
fn a_chip_gives_its_temperatures_with_the_label_and_the_limits() {
    let tree = Tree::new();
    tree.put("class/hwmon/hwmon1/name", "k10temp\n");
    tree.put("class/hwmon/hwmon1/temp1_input", "45250\n");
    tree.put("class/hwmon/hwmon1/temp1_label", "Tctl\n");
    tree.put("class/hwmon/hwmon1/temp1_max", "95000\n");
    tree.put("class/hwmon/hwmon1/temp1_crit", "105000\n");
    let snapshot = tree.read();
    let sensor = find(&snapshot, "hwmon1/temp1");
    assert_eq!(
        (sensor.chip.as_str(), sensor.label.as_str()),
        ("k10temp", "Tctl")
    );
    assert_eq!(sensor.kind, Kind::Temperature);
    assert_eq!(
        (sensor.value, sensor.high, sensor.critical),
        (45.25, Some(95.0), Some(105.0))
    );
}

#[test]
fn fans_voltages_currents_power_and_frequencies_are_given_in_the_units_a_person_reads() {
    let tree = Tree::new();
    tree.put("class/hwmon/hwmon2/fan1_input", "1200\n");
    tree.put("class/hwmon/hwmon2/in0_input", "1212\n");
    tree.put("class/hwmon/hwmon2/curr1_input", "2500\n");
    tree.put("class/hwmon/hwmon2/power1_average", "65000000\n");
    tree.put("class/hwmon/hwmon2/freq1_input", "2400000000\n");
    let snapshot = tree.read();
    assert_eq!(find(&snapshot, "hwmon2/fan1").value, 1200.0);
    assert_eq!(find(&snapshot, "hwmon2/in0").value, 1.212);
    assert_eq!(find(&snapshot, "hwmon2/curr1").value, 2.5);
    assert_eq!(find(&snapshot, "hwmon2/power1").value, 65.0);
    assert_eq!(find(&snapshot, "hwmon2/freq1").value, 2400.0);
    assert_eq!(
        find(&snapshot, "hwmon2/fan1").label,
        "fan1",
        "no label: its own name"
    );
}

#[test]
fn a_chip_with_no_name_is_called_by_its_folder_and_two_of_one_name_are_told_apart() {
    let tree = Tree::new();
    tree.put("class/hwmon/hwmon3/temp1_input", "30000");
    tree.put("class/hwmon/hwmon4/name", "spd5118");
    tree.put("class/hwmon/hwmon5/name", "spd5118");
    tree.put("class/hwmon/hwmon4/temp1_input", "31000");
    tree.put("class/hwmon/hwmon5/temp1_input", "32000");
    let snapshot = tree.read();
    assert_eq!(find(&snapshot, "hwmon3/temp1").chip, "hwmon3");
    assert_ne!(
        find(&snapshot, "hwmon4/temp1").id,
        find(&snapshot, "hwmon5/temp1").id
    );
}

#[test]
fn a_file_that_is_not_a_number_is_a_sensor_that_is_left_out() {
    let tree = Tree::new();
    tree.put("class/hwmon/hwmon1/temp1_input", "not a number");
    tree.put("class/hwmon/hwmon1/temp2_input", "40000");
    tree.put("class/hwmon/hwmon1/temp3_input", "");
    let ids: Vec<String> = tree.read().sensors.into_iter().map(|s| s.id).collect();
    assert_eq!(ids, ["hwmon1/temp2"]);
}

#[test]
fn names_that_a_driver_makes_up_are_cleaned_and_bounded() {
    let tree = Tree::new();
    tree.put("class/hwmon/hwmon1/name", "chip\u{1b}[2J");
    tree.put("class/hwmon/hwmon1/temp1_input", "1000");
    tree.put("class/hwmon/hwmon1/temp1_label", &"L".repeat(500));
    let snapshot = tree.read();
    let sensor = find(&snapshot, "hwmon1/temp1");
    assert_eq!(sensor.chip, "chip?[2J");
    assert_eq!(sensor.label.len(), MAX_NAME);
}

#[test]
fn the_scheduler_of_the_cpu_is_told_only_while_sched_ext_is_in_charge() {
    let tree = Tree::new();
    assert_eq!(tree.read().scheduler, None);
    tree.put("kernel/sched_ext/state", "enabled\n");
    tree.put("kernel/sched_ext/root/ops", "lavd_1.0.20\n");
    assert_eq!(tree.read().scheduler.as_deref(), Some("lavd_1.0.20"));
    tree.put("kernel/sched_ext/state", "disabled\n");
    assert_eq!(tree.read().scheduler, None);
}

#[test]
fn a_machine_with_nothing_to_read_has_no_sensors_and_no_error() {
    let tree = Tree::new();
    assert!(tree.read().sensors.is_empty());
}

#[test]
fn no_more_sensors_than_the_most_are_taken() {
    let tree = Tree::new();
    for chip in 0..20 {
        for n in 1..=40 {
            tree.put(&format!("class/hwmon/hwmon{chip}/temp{n}_input"), "1000");
        }
    }
    assert_eq!(tree.read().sensors.len(), MAX_SENSORS);
}

#[test]
fn the_frequency_of_each_processor_is_read_in_mhz() {
    let tree = Tree::new();
    tree.put(
        "devices/system/cpu/cpu0/cpufreq/scaling_cur_freq",
        "3400000",
    );
    tree.put("devices/system/cpu/cpu1/cpufreq/scaling_cur_freq", "800000");
    tree.put("devices/system/cpu/cpu2/online", "1");
    let snapshot = tree.read();
    assert_eq!(find(&snapshot, "cpu/cpu0").value, 3400.0);
    assert_eq!(find(&snapshot, "cpu/cpu1").value, 800.0);
    assert!(
        snapshot.sensors.iter().all(|s| s.id != "cpu/cpu2"),
        "no frequency: left out"
    );
}

#[test]
fn the_sensors_of_a_card_are_grouped_under_its_place_on_the_bus_not_under_the_name_of_the_chip() {
    let tree = Tree::new();
    tree.card("0000:03:00.0", "0x1002", "amdgpu", "card1");
    tree.hwmon_of("hwmon7", "0000:03:00.0", "amdgpu");
    tree.put("class/hwmon/hwmon7/temp1_input", "61000");
    tree.put("class/hwmon/hwmon7/temp1_label", "edge");
    tree.put("class/hwmon/hwmon2/name", "nvme");
    tree.put("class/hwmon/hwmon2/temp1_input", "40000");
    tree.put("class/drm/card1/device/gpu_busy_percent", "37");
    let snapshot = tree.read();
    assert_eq!(
        find(&snapshot, "hwmon7/temp1").chip,
        "AMD GPU 0000:03:00.0 (amdgpu)"
    );
    assert_eq!(
        find(&snapshot, "gpu/0000:03:00.0/busy").chip,
        "AMD GPU 0000:03:00.0 (amdgpu)"
    );
    assert_eq!(
        find(&snapshot, "hwmon2/temp1").chip,
        "nvme",
        "what is not a card keeps its name"
    );
}

#[test]
fn an_integrated_card_and_a_discrete_one_are_told_apart_by_their_address() {
    let tree = Tree::new();
    tree.card("0000:00:02.0", "0x8086", "i915", "card0");
    tree.put("class/drm/card0/gt_cur_freq_mhz", "350");
    tree.card("0000:03:00.0", "0x1002", "amdgpu", "card1");
    tree.put("class/drm/card1/device/gpu_busy_percent", "80");
    let snapshot = tree.read();
    assert_eq!(
        find(&snapshot, "gpu/0000:00:02.0/gt_cur").chip,
        "Intel GPU 0000:00:02.0 (i915)"
    );
    assert_eq!(find(&snapshot, "gpu/0000:03:00.0/busy").value, 80.0);
    assert_ne!(
        find(&snapshot, "gpu/0000:00:02.0/gt_cur").chip,
        find(&snapshot, "gpu/0000:03:00.0/busy").chip
    );
}

struct Fake(Vec<crate::nvidia::Card>);

impl Nvidia for Fake {
    fn read(&self, _asleep: &[String]) -> Vec<crate::nvidia::Card> {
        self.0.clone()
    }
}

#[test]
fn an_nvidia_card_is_shown_when_its_reader_is_there_and_not_otherwise() {
    let card = crate::nvidia::Card {
        pci: "0000:01:00.0".into(),
        name: "RTX".into(),
        temperature: Some(55.0),
        ..Default::default()
    };
    let tree = Tree::new();
    let with = Sysfs::with_nvidia(tree.0.clone(), Arc::new(Fake(vec![card]))).read();
    assert_eq!(find(&with, "nvml/0000:01:00.0/temp").value, 55.0);
    assert!(
        tree.read()
            .sensors
            .iter()
            .all(|s| !s.id.starts_with("nvml"))
    );
}

#[test]
fn the_cards_that_take_a_power_limit_are_in_the_snapshot() {
    let tree = Tree::new();
    tree.put("bus/pci/devices/0000:03:00.0/class", "0x030000\n");
    tree.hwmon_of("hwmon7", "0000:03:00.0", "amdgpu");
    for (file, watts) in [
        ("power1_cap", 200),
        ("power1_cap_min", 100),
        ("power1_cap_max", 250),
        ("power1_cap_default", 220),
    ] {
        tree.put(
            &format!("class/hwmon/hwmon7/{file}"),
            &format!("{}\n", watts * 1_000_000),
        );
    }
    let cards = tree.read().cards;
    assert_eq!(cards.len(), 1);
    assert_eq!((cards[0].min, cards[0].max), (100, 250));
}
