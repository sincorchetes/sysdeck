use super::*;

fn unit(name: &str) -> UnitUsage {
    UnitUsage {
        name: name.into(),
        ..UnitUsage::default()
    }
}

#[test]
fn a_percentage_has_one_decimal_and_a_missing_one_is_a_dash() {
    assert_eq!(percent(Some(12.34)), "12.3%");
    assert_eq!(percent(Some(0.0)), "0.0%");
    assert_eq!(percent(None), "-");
}

#[test]
fn bytes_and_counts_are_a_dash_when_missing() {
    assert_eq!(bytes(Some(1536)), "1.5 KiB");
    assert_eq!(bytes(None), "-");
    assert_eq!(count(Some(7)), "7");
    assert_eq!(count(None), "-");
}

#[test]
fn the_service_suffix_is_dropped_only_at_the_end() {
    assert_eq!(service_name(&unit("sshd.service")), "sshd");
    assert_eq!(service_name(&unit("a.service.service")), "a.service");
    assert_eq!(service_name(&unit("odd")), "odd");
}

#[test]
fn a_row_lists_the_six_columns_in_order() {
    let u = UnitUsage {
        name: "busy.service".into(),
        cpu_nsec: Some(1),
        cpu_percent: Some(50.0),
        memory_bytes: Some(2048),
        tasks: Some(3),
        io_read_bytes: Some(1024),
        io_write_bytes: None,
        ..UnitUsage::default()
    };
    assert_eq!(
        row(&u),
        ["busy", "50.0%", "2.0 KiB", "3", "1.0 KiB", "-"].map(String::from)
    );
}

#[test]
fn the_header_names_the_six_columns() {
    assert_eq!(
        header(),
        ["SERVICE", "CPU", "MEMORY", "TASKS", "IO READ", "IO WRITE"].map(String::from)
    );
}
