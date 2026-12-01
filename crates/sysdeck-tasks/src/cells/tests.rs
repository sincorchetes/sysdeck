use sysdeck_core::rates::Rates;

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
fn a_row_lists_the_eight_columns_in_order() {
    let u = UnitUsage {
        name: "busy.service".into(),
        cpu_nsec: Some(1),
        cpu_percent: Some(50.0),
        memory_bytes: Some(2048),
        tasks: Some(3),
        // Totals since the start: the row shows how fast, not these.
        io_read_bytes: Some(1 << 40),
        rates: Rates {
            io_read: Some(1024.0),
            io_write: None,
            net_in: Some(5.0 * 1024.0 * 1024.0),
            net_out: Some(0.0),
        },
        ..UnitUsage::default()
    };
    assert_eq!(
        row(&u),
        [
            "busy",
            "50.0%",
            "2.0 KiB",
            "3",
            "1.0 KiB/s",
            "-",
            "5.0 MiB/s",
            "0 B/s"
        ]
        .map(String::from)
    );
}

#[test]
fn a_unit_with_no_rates_yet_shows_dashes_for_them() {
    let u = UnitUsage {
        name: "new.service".into(),
        ..UnitUsage::default()
    };

    assert_eq!(row(&u)[4..], ["-", "-", "-", "-"].map(String::from));
}

#[test]
fn a_rate_is_bytes_a_second_or_a_dash() {
    assert_eq!(rate(Some(1536.0)), "1.5 KiB/s");
    assert_eq!(rate(Some(0.0)), "0 B/s");
    assert_eq!(rate(None), "-");
}

#[test]
fn the_header_names_the_eight_columns() {
    assert_eq!(
        header(),
        [
            "SERVICE",
            "CPU",
            "MEMORY",
            "TASKS",
            "IO READ/s",
            "IO WRITE/s",
            "NET ↓",
            "NET ↑"
        ]
        .map(String::from)
    );
}
