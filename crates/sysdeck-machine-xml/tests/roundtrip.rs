mod common;

use common::{LINUX, WINDOWS11, applicable, home, host};
use sysdeck_machine_spec::{Applicable, DiskSource, Loaded, check};
use sysdeck_machine_xml::{ReadDomain, read_domain, to_xml};

fn read_back(xml: &str) -> ReadDomain {
    read_domain(xml.as_bytes()).expect("reads")
}

fn reapply(read: &ReadDomain) -> Applicable {
    let draft = check(read.profile.clone(), &host()).expect("the read profile passes the checks");
    match Loaded::of(draft) {
        Loaded::Applicable(applicable) => applicable,
        Loaded::Draft(_) => panic!("a draft"),
    }
}

#[test]
fn what_the_writer_writes_the_reader_reads_back_whole() {
    for toml in [WINDOWS11, LINUX] {
        let original = applicable(toml);
        let xml = to_xml(&original, &home()).expect("xml");
        let read = read_back(&xml);
        assert_eq!(read.unmapped, Vec::<String>::new(), "{xml}");
        assert!(read.exportable());
        let (a, b) = (original.profile(), &read.profile);
        assert_eq!(
            (&a.name, &a.uuid, &a.description),
            (&b.name, &b.uuid, &b.description)
        );
        assert_eq!(
            (a.machine, &a.boot, a.video, a.sound),
            (b.machine, &b.boot, b.video, b.sound)
        );
        assert_eq!(
            (&a.cpu, &a.memory, &a.graphics),
            (&b.cpu, &b.memory, &b.graphics)
        );
        assert_eq!(
            (&a.channels, &a.firmware, a.usb_redirect),
            (&b.channels, &b.firmware, b.usb_redirect)
        );
        assert_eq!(&a.networks, &b.networks);
        for (mine, theirs) in a.shared_folders.iter().zip(&b.shared_folders) {
            assert_eq!(
                mine.host_path.resolve(&home()).expect("resolves"),
                theirs.host_path
            );
            assert_eq!((&mine.tag, mine.read_only), (&theirs.tag, theirs.read_only));
        }
        assert_eq!(a.shared_folders.len(), b.shared_folders.len());
        assert_eq!(a.disks.len(), b.disks.len());
    }
}

#[test]
fn profile_to_xml_to_profile_to_xml_is_a_fixed_point() {
    for toml in [WINDOWS11, LINUX] {
        let first = to_xml(&applicable(toml), &home()).expect("xml");
        let second = to_xml(&reapply(&read_back(&first)), &home()).expect("xml again");
        assert_eq!(first, second);
    }
}

#[test]
fn a_new_disk_comes_back_as_the_volume_libvirt_made() {
    let xml = to_xml(&applicable(LINUX), &home()).expect("xml");
    let read = read_back(&xml);
    let DiskSource::Volume(volume) = &read.profile.disks[0].source else {
        panic!("not a volume");
    };
    assert_eq!(volume.name.as_str(), "debian-dev-system.qcow2");
    assert_eq!(volume.pool.as_str(), "default");
    assert_eq!(read.profile.disks[0].id.as_str(), "vda");
}

#[test]
fn the_clock_tells_the_windows_template_and_nothing_else_does() {
    let windows = read_back(&to_xml(&applicable(WINDOWS11), &home()).expect("xml"));
    let linux = read_back(&to_xml(&applicable(LINUX), &home()).expect("xml"));
    assert!(windows.profile.template.is_some());
    assert!(linux.profile.template.is_none());
}
