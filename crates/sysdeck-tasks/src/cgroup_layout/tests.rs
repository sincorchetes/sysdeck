use super::*;

fn row() -> [String; CELLS] {
    std::array::from_fn(|at| format!("c{at}"))
}

#[test]
fn a_wide_terminal_shows_everything_and_a_narrow_one_less() {
    assert_eq!(Layout::for_width(200), Layout::Full);
    assert_eq!(Layout::for_width(140), Layout::Full);
    assert_eq!(Layout::for_width(139), Layout::NoNet);
    assert_eq!(Layout::for_width(100), Layout::NoNet);
    assert_eq!(Layout::for_width(99), Layout::Compact);
    assert_eq!(Layout::for_width(0), Layout::Compact);
}

#[test]
fn the_network_goes_first_and_then_the_trend() {
    assert_eq!(Layout::Full.columns().len(), 9);
    assert!(!Layout::NoNet.columns().contains(&NET_IN));
    assert!(!Layout::NoNet.columns().contains(&NET_OUT));
    assert!(Layout::NoNet.columns().contains(&TREND));
    assert!(!Layout::Compact.columns().contains(&TREND));
    for needed in [CPU, MEMORY, LIMIT, TASKS, IO_READ, IO_WRITE] {
        assert!(Layout::Compact.columns().contains(&needed), "{needed}");
    }
}

#[test]
fn every_layout_has_a_width_for_each_column_it_shows() {
    for layout in [Layout::Full, Layout::NoNet, Layout::Compact] {
        assert_eq!(layout.widths().len(), layout.columns().len());
    }
    assert_eq!(Layout::Full.widths(), [7, 16, 10, 10, 6, 11, 11, 11, 11]);
    assert_eq!(Layout::Compact.widths(), [7, 10, 10, 6, 11, 11]);
}

#[test]
fn the_name_takes_what_the_columns_shown_leave() {
    // 7 + 16 + 10 + 10 + 6 + 4 * 11 plus nine gaps of 2.
    assert_eq!(Layout::Full.name_width(200), 200 - 111);
    // Without the network: 7 + 16 + 10 + 10 + 6 + 2 * 11 plus seven gaps.
    assert_eq!(Layout::NoNet.name_width(120), 120 - 85);
    assert_eq!(
        Layout::Compact.name_width(10),
        12,
        "never less than the minimum"
    );
}

#[test]
fn a_layout_picks_the_cells_it_shows_with_the_name_first() {
    assert_eq!(
        Layout::Compact.pick(&row()),
        ["c0", "c1", "c3", "c4", "c5", "c6", "c7"]
    );
    assert_eq!(Layout::Full.pick(&row()).len(), CELLS);
    assert_eq!(Layout::NoNet.pick(&row()).last().unwrap(), "c7");
}

#[test]
fn the_position_of_a_shown_cell_leads_back_to_its_cell() {
    assert_eq!(Layout::Full.cell_at(0), NAME);
    assert_eq!(Layout::Full.cell_at(2), TREND);
    assert_eq!(Layout::Compact.cell_at(2), MEMORY, "the trend is not shown");
    assert_eq!(Layout::Compact.cell_at(6), IO_WRITE);
}
