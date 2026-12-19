use super::*;

fn domain() -> DomainRef {
    DomainRef {
        name: "vm".into(),
        uuid: [1; 16],
        id: 7,
    }
}

fn p(field: &str, value: Value) -> Param {
    Param {
        field: field.into(),
        value,
    }
}

fn size() -> Vec<Param> {
    vec![
        p("state.state", Value::Int(1)),
        p("vcpu.maximum", Value::UInt(4)),
        p("balloon.maximum", Value::ULLong(2048)),
    ]
}

#[test]
fn a_domain_is_its_state_its_size_and_its_two_flags() {
    let raw = raw_domain(&domain(), &size(), true, false).unwrap();
    assert_eq!(raw.uuid, "01010101-0101-0101-0101-010101010101");
    assert_eq!(
        (raw.name.as_str(), raw.state, raw.vcpus, raw.memory_kib),
        ("vm", 1, 4, 2048)
    );
    assert_eq!((raw.autostart, raw.persistent), (true, false));
    assert!(
        !raw_domain(&domain(), &size(), false, true)
            .unwrap()
            .autostart
    );
}

#[test]
fn what_is_missing_or_of_the_wrong_type_is_malformed() {
    for missing in ["state.state", "vcpu.maximum", "balloon.maximum"] {
        let params: Vec<Param> = size().into_iter().filter(|p| p.field != missing).collect();
        assert!(
            matches!(
                raw_domain(&domain(), &params, false, false),
                Err(HvError::Malformed(_))
            ),
            "{missing}"
        );
    }
    let mut state = size();
    state[0] = p("state.state", Value::UInt(1));
    assert!(raw_domain(&domain(), &state, false, false).is_err());
    let mut huge = size();
    huge[1] = p("vcpu.maximum", Value::ULLong(u64::MAX));
    assert!(raw_domain(&domain(), &huge, false, false).is_err());
    let mut negative = size();
    negative[2] = p("balloon.maximum", Value::Int(-1));
    assert!(raw_domain(&domain(), &negative, false, false).is_err());
}

#[test]
fn the_nil_uuid_is_refused() {
    let nil = DomainRef {
        uuid: [0; 16],
        ..domain()
    };
    assert!(matches!(
        raw_domain(&nil, &size(), false, false),
        Err(HvError::Malformed(_))
    ));
    assert!(matches!(raw_stats(&nil, &[]), Err(HvError::Malformed(_))));
}

#[test]
fn the_counters_are_summed_over_disks_and_cards() {
    let params = vec![
        p("cpu.time", Value::ULLong(5)),
        p("balloon.current", Value::ULLong(6)),
        p("block.0.rd.bytes", Value::ULLong(10)),
        p("block.1.rd.bytes", Value::ULLong(20)),
        p("block.0.wr.bytes", Value::ULLong(1)),
        p("net.0.rx.bytes", Value::ULLong(100)),
        p("net.0.tx.bytes", Value::ULLong(3)),
        p("block.0.name", Value::Text("vda".into())),
    ];
    let raw = raw_stats(&domain(), &params).unwrap();
    assert_eq!(
        (
            raw.cpu_time_ns,
            raw.balloon_kib,
            raw.disk_read_bytes,
            raw.disk_write_bytes
        ),
        (5, Some(6), 30, 1)
    );
    assert_eq!((raw.net_rx_bytes, raw.net_tx_bytes), (100, 3));
    assert_eq!(raw_stats(&domain(), &[]).unwrap().balloon_kib, None);
}

#[test]
fn a_counter_that_is_not_a_number_is_malformed() {
    for field in [
        "cpu.time",
        "balloon.current",
        "block.0.rd.bytes",
        "net.0.tx.bytes",
    ] {
        let params = vec![p(field, Value::Text("x".into()))];
        assert!(
            matches!(raw_stats(&domain(), &params), Err(HvError::Malformed(_))),
            "{field}"
        );
    }
}
