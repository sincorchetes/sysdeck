use std::time::Duration;

use sysdeck_core::host::{LoadAverage, MemoryInfo};

use super::*;

fn text(spans: &[Span<'static>]) -> String {
    spans.iter().map(|s| s.content.as_ref()).collect()
}

fn host(cores: Vec<Option<f64>>) -> HostUsage {
    HostUsage {
        cores,
        memory: MemoryInfo {
            total: 4096,
            available: 2048,
            swap_total: 0,
            swap_free: 0,
        },
        load: LoadAverage {
            one: 0.7,
            five: 2.456,
            fifteen: 3.0,
        },
        uptime: Duration::from_secs(269_379),
        pressure: Default::default(),
        net: vec![],
    }
}

#[test]
fn the_network_line_comes_last_when_an_interface_has_moved_something() {
    use sysdeck_core::host::InterfaceUsage;

    let with = HostUsage {
        net: vec![InterfaceUsage {
            name: "eth0".into(),
            rx_bytes: 10,
            tx_bytes: 10,
            ..InterfaceUsage::default()
        }],
        ..host(vec![Some(1.0)])
    };
    let without = host(vec![Some(1.0)]);

    let lines_with = ready(&with, 120);
    let lines_without = ready(&without, 120);

    assert_eq!(lines_with.len(), lines_without.len() + 1);
    let last: String = lines_with
        .last()
        .unwrap()
        .spans
        .iter()
        .map(|s| s.content.as_ref())
        .collect();
    assert!(last.starts_with("Network"), "{last}");
}

#[test]
fn the_pressure_line_follows_the_summary_when_the_kernel_keeps_pressure() {
    use sysdeck_core::host::{Pressure, pressure::Stall};

    let with = HostUsage {
        pressure: Pressure {
            cpu: Some(Stall::default()),
            ..Pressure::default()
        },
        ..host(vec![Some(1.0)])
    };
    let without = host(vec![Some(1.0)]);

    let lines_with = ready(&with, 80);
    let lines_without = ready(&without, 80);

    assert_eq!(lines_with.len(), lines_without.len() + 1);
    let last: String = lines_with
        .last()
        .unwrap()
        .spans
        .iter()
        .map(|s| s.content.as_ref())
        .collect();
    assert!(last.starts_with("Pressure"), "{last}");
}

#[test]
fn a_meter_fills_its_fraction_and_puts_the_text_at_the_right() {
    let spans = meter("1".into(), Some(0.5), "50.0%".into(), 24);
    // label 3 + '[' + 19 inside + ']'
    assert_eq!(text(&spans), "  1[||||||||||    50.0%]");
}

#[test]
fn a_full_meter_is_red_and_an_empty_one_is_green() {
    assert_eq!(
        meter("1".into(), Some(1.0), String::new(), 14)[1].style.fg,
        Some(palette::bad())
    );
    assert_eq!(
        meter("1".into(), Some(0.0), String::new(), 14)[1].style.fg,
        Some(palette::good())
    );
}

#[test]
fn the_color_changes_at_half_and_at_four_fifths() {
    assert_eq!(level(0.49), palette::good());
    assert_eq!(level(0.5), palette::warn());
    assert_eq!(level(0.79), palette::warn());
    assert_eq!(level(0.8), palette::bad());
}

#[test]
fn text_that_does_not_fit_is_dropped() {
    let spans = meter("1".into(), Some(0.0), "100.0% of it".into(), 10);
    assert_eq!(text(&spans), "  1[     ]");
}

#[test]
fn an_unknown_fraction_draws_an_empty_bar() {
    let spans = meter("1".into(), None, "-".into(), 12);
    assert_eq!(text(&spans), "  1[      -]");
}

#[test]
fn a_fraction_beyond_the_range_is_clamped() {
    let spans = meter("1".into(), Some(7.0), String::new(), 10);
    assert_eq!(text(&spans), "  1[|||||]");
}

#[test]
fn a_meter_narrower_than_its_frame_is_just_the_frame() {
    assert_eq!(text(&meter("1".into(), Some(0.5), "x".into(), 2)), "  1[]");
}

#[test]
fn a_core_shows_its_percentage_or_a_dash_before_the_second_reading() {
    assert!(text(&core_meter(3, Some(12.34), 30)).ends_with("12.3%]"));
    assert!(text(&core_meter(3, None, 30)).ends_with("-]"));
}

#[test]
fn memory_shows_used_over_total() {
    let spans = memory_meter("Mem".into(), 2048, 4096, 30);
    assert!(text(&spans).contains("2.0 KiB/4.0 KiB"), "{}", text(&spans));
}

#[test]
fn memory_without_a_total_is_an_empty_bar() {
    let spans = memory_meter("Swp".into(), 0, 0, 30);
    assert!(text(&spans).contains("0 B/0 B"));
    assert_eq!(spans[1].content, "");
}

#[test]
fn nothing_is_shown_until_the_first_reading() {
    assert!(lines(&Load::Idle, 80).is_empty());
    assert!(lines(&Load::Loading, 80).is_empty());
}

#[test]
fn a_failure_is_one_line_with_its_reason() {
    let out = lines(&Load::Failed("no proc".into()), 80);
    assert_eq!(out.len(), 1);
    assert!(out[0].to_string().contains("no proc"));
}

#[test]
fn cores_are_numbered_from_one_and_laid_out_in_columns_by_width() {
    let cores = vec![Some(1.0); 4];
    let wide = lines(&Load::Ready(host(cores.clone())), 130); // 4 columns
    assert_eq!(wide.len(), 1 + 1 + 1, "cores, memory+swap, summary");
    let narrow = lines(&Load::Ready(host(cores)), 40); // 1 column
    assert_eq!(narrow.len(), 4 + 2 + 1);
    assert!(narrow[0].to_string().starts_with("  1["));
    assert!(narrow[3].to_string().starts_with("  4["));
}

#[test]
fn at_most_four_columns_however_wide_the_terminal() {
    let out = lines(&Load::Ready(host(vec![Some(1.0); 8])), 400);
    assert_eq!(out.len(), 2 + 1 + 1);
}

#[test]
fn memory_and_swap_come_after_the_cores_and_the_summary_last() {
    let out = lines(&Load::Ready(host(vec![Some(1.0)])), 80);
    let rows: Vec<String> = out.iter().map(ToString::to_string).collect();
    assert!(
        rows[1].contains("Mem[") && rows[1].contains("Swp["),
        "{rows:?}"
    );
    assert!(rows[2].contains("Load average: 0.70 2.46 3.00"), "{rows:?}");
    assert!(rows[2].contains("Uptime: 3d 02:49:39"), "{rows:?}");
}

#[test]
fn every_row_fits_the_width() {
    for width in [20, 30, 59, 60, 61, 100, 133] {
        for row in lines(&Load::Ready(host(vec![Some(55.5); 9])), width) {
            let shown = row.to_string().chars().count();
            // The summary is plain text and may be cut by the terminal; meters never overflow.
            if !row.to_string().contains("Load") {
                assert!(shown <= width, "{width}: {row}");
            }
        }
    }
}
