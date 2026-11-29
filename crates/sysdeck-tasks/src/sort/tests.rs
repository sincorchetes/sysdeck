use super::*;

fn unit(name: &str) -> UnitUsage {
    UnitUsage {
        name: name.into(),
        ..UnitUsage::default()
    }
}

fn names(units: &[UnitUsage]) -> Vec<&str> {
    units.iter().map(|u| u.name.as_str()).collect()
}

#[test]
fn the_keys_cycle_in_order_and_wrap() {
    let mut key = SortKey::default();
    assert_eq!(key, SortKey::Cpu);
    let mut seen = vec![key];
    for _ in 0..SortKey::ALL.len() {
        key = key.next();
        seen.push(key);
    }
    assert_eq!(
        seen,
        [
            SortKey::Cpu,
            SortKey::Memory,
            SortKey::Tasks,
            SortKey::Io,
            SortKey::Name,
            SortKey::Cpu
        ]
    );
}

#[test]
fn io_adds_reads_and_writes_and_is_missing_only_without_both() {
    let mut u = unit("a");
    assert_eq!(io_total(&u), None);
    u.io_read_bytes = Some(5);
    assert_eq!(io_total(&u), Some(5));
    u.io_write_bytes = Some(7);
    assert_eq!(io_total(&u), Some(12));
    u.io_read_bytes = None;
    assert_eq!(io_total(&u), Some(7));
    u.io_read_bytes = Some(u64::MAX);
    assert_eq!(
        io_total(&u),
        Some(u64::MAX),
        "saturates instead of wrapping"
    );
}

#[test]
fn cpu_goes_from_the_busiest_and_unmeasured_services_go_last() {
    let mut units = [unit("none"), unit("low"), unit("high")];
    units[1].cpu_percent = Some(1.5);
    units[2].cpu_percent = Some(80.0);
    sort(&mut units, SortKey::Cpu);
    assert_eq!(names(&units), ["high", "low", "none"]);
}

#[test]
fn memory_tasks_and_io_go_from_the_biggest() {
    let mut units = [unit("a"), unit("b"), unit("c")];
    units[0].memory_bytes = Some(10);
    units[1].memory_bytes = Some(30);
    units[2].memory_bytes = None;
    units[0].tasks = Some(9);
    units[1].tasks = Some(1);
    units[2].tasks = Some(5);
    units[0].io_read_bytes = Some(1);
    units[1].io_write_bytes = Some(2);
    units[2].io_read_bytes = Some(100);

    sort(&mut units, SortKey::Memory);
    assert_eq!(names(&units), ["b", "a", "c"]);
    sort(&mut units, SortKey::Tasks);
    assert_eq!(names(&units), ["a", "c", "b"]);
    sort(&mut units, SortKey::Io);
    assert_eq!(names(&units), ["c", "b", "a"]);
}

#[test]
fn name_goes_from_a_to_z() {
    let mut units = [unit("sshd"), unit("avahi"), unit("cron")];
    sort(&mut units, SortKey::Name);
    assert_eq!(names(&units), ["avahi", "cron", "sshd"]);
}

#[test]
fn ties_are_broken_by_name() {
    let mut units = [unit("b"), unit("a"), unit("c")];
    for u in &mut units {
        u.memory_bytes = Some(4);
    }
    sort(&mut units, SortKey::Memory);
    assert_eq!(names(&units), ["a", "b", "c"]);
}
