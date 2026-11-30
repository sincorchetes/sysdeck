use super::*;

fn parsed(text: &str) -> Limit {
    Limit::parse(text).unwrap()
}

#[test]
fn every_limit_has_its_property_and_its_word_and_the_words_read_back() {
    let properties: Vec<&str> = LimitKind::ALL.iter().map(|k| k.property()).collect();
    assert_eq!(
        properties,
        [
            "CPUWeight",
            "IOWeight",
            "MemoryMax",
            "MemoryHigh",
            "TasksMax"
        ]
    );
    for kind in LimitKind::ALL {
        assert_eq!(LimitKind::from_word(kind.word()), Some(kind));
    }
    assert_eq!(
        LimitKind::from_word("CPUWeight"),
        None,
        "the typed word, not the property"
    );
}

#[test]
fn only_the_memory_limits_are_amounts_of_memory() {
    let memory: Vec<LimitKind> = LimitKind::ALL
        .into_iter()
        .filter(|k| k.is_memory())
        .collect();
    assert_eq!(memory, [LimitKind::MemoryMax, LimitKind::MemoryHigh]);
}

#[test]
fn a_weight_is_a_plain_number_between_one_and_ten_thousand() {
    assert_eq!(parsed("cpu 200").value, Some(200));
    assert_eq!(parsed("io 1").value, Some(1));
    assert_eq!(parsed("cpu 10000").value, Some(10_000));
    assert_eq!(
        Limit::parse("cpu 0"),
        Err(LimitError::OutOfRange(LimitKind::CpuWeight))
    );
    assert_eq!(
        Limit::parse("io 10001"),
        Err(LimitError::OutOfRange(LimitKind::IoWeight))
    );
}

#[test]
fn memory_takes_a_unit_and_nothing_else_does() {
    assert_eq!(parsed("mem 2G").value, Some(2 << 30));
    assert_eq!(parsed("mem 512m").value, Some(512 << 20));
    assert_eq!(parsed("high 1GiB").value, Some(1 << 30));
    assert_eq!(
        parsed("mem 1024k").value,
        Some(MIN_MEMORY),
        "the smallest one that fits"
    );
    assert_eq!(parsed("mem 1T").value, Some(1 << 40));
    assert_eq!(
        parsed("mem 1048576").value,
        Some(MIN_MEMORY),
        "bytes, with no unit"
    );
    assert!(matches!(
        Limit::parse("cpu 2G"),
        Err(LimitError::BadValue(_))
    ));
    assert!(matches!(
        Limit::parse("tasks 5k"),
        Err(LimitError::BadValue(_))
    ));
}

#[test]
fn memory_below_a_megabyte_is_refused() {
    assert_eq!(
        Limit::parse("mem 512k"),
        Err(LimitError::OutOfRange(LimitKind::MemoryMax))
    );
    assert_eq!(
        Limit::parse("high 0"),
        Err(LimitError::OutOfRange(LimitKind::MemoryHigh))
    );
}

#[test]
fn tasks_is_at_least_one() {
    assert_eq!(parsed("tasks 512").value, Some(512));
    assert_eq!(
        Limit::parse("tasks 0"),
        Err(LimitError::OutOfRange(LimitKind::TasksMax))
    );
}

#[test]
fn the_words_that_take_a_limit_off_leave_no_value() {
    for word in ["none", "default", "off", "unset", "NONE"] {
        assert_eq!(parsed(&format!("mem {word}")).value, None, "{word}");
    }
    assert_eq!(
        parsed("cpu default").raw(),
        u64::MAX,
        "systemd's marker for not set"
    );
    assert_eq!(parsed("mem 1G").raw(), 1 << 30);
}

#[test]
fn the_kind_is_read_whatever_the_case_and_the_spacing() {
    assert_eq!(parsed("  MEM   2g "), parsed("mem 2G"));
}

#[test]
fn what_cannot_be_read_says_why() {
    assert_eq!(Limit::parse(""), Err(LimitError::Empty));
    assert_eq!(Limit::parse("   "), Err(LimitError::Empty));
    assert_eq!(
        Limit::parse("swap 1G"),
        Err(LimitError::UnknownKind("swap".into()))
    );
    assert_eq!(
        Limit::parse("mem"),
        Err(LimitError::MissingValue(LimitKind::MemoryMax))
    );
    assert!(matches!(
        Limit::parse("mem lots"),
        Err(LimitError::BadValue(_))
    ));
    assert!(matches!(
        Limit::parse("mem 2G extra"),
        Err(LimitError::BadValue(_))
    ));
    assert!(matches!(
        Limit::parse("mem -1"),
        Err(LimitError::BadValue(_))
    ));
    assert!(matches!(
        Limit::parse("mem 2.5G"),
        Err(LimitError::BadValue(_))
    ));
}

#[test]
fn a_number_too_big_to_hold_is_refused_not_wrapped() {
    assert!(matches!(
        Limit::parse("mem 99999999999999T"),
        Err(LimitError::BadValue(_))
    ));
    assert!(matches!(
        Limit::parse("mem 99999999999999999999"),
        Err(LimitError::BadValue(_))
    ));
    assert_eq!(
        Limit::parse(&format!("mem {}", u64::MAX)),
        Err(LimitError::OutOfRange(LimitKind::MemoryMax)),
        "the marker for not set is not a limit"
    );
}

#[test]
fn every_failure_explains_itself() {
    let cases = [
        (LimitError::Empty, "nothing to set"),
        (
            LimitError::UnknownKind("swap".into()),
            "\"swap\" is not a limit sysdeck sets",
        ),
        (
            LimitError::MissingValue(LimitKind::TasksMax),
            "tasks needs a value",
        ),
        (
            LimitError::BadValue("x".into()),
            "\"x\" is not a value for that limit",
        ),
        (
            LimitError::OutOfRange(LimitKind::CpuWeight),
            "that is out of range for cpu",
        ),
    ];
    for (error, want) in cases {
        assert_eq!(error.to_string(), want);
    }
}

#[test]
fn what_systemd_reports_as_not_set_is_none() {
    let limits = Limits::from_raw(100, u64::MAX, 1 << 30, u64::MAX, 4096);

    assert_eq!(
        limits,
        Limits {
            cpu_weight: Some(100),
            io_weight: None,
            memory_max: Some(1 << 30),
            memory_high: None,
            tasks_max: Some(4096),
        }
    );
    assert_eq!(limits.of(LimitKind::CpuWeight), Some(100));
    assert_eq!(limits.of(LimitKind::IoWeight), None);
    assert_eq!(limits.of(LimitKind::MemoryMax), Some(1 << 30));
    assert_eq!(limits.of(LimitKind::MemoryHigh), None);
    assert_eq!(limits.of(LimitKind::TasksMax), Some(4096));
}
