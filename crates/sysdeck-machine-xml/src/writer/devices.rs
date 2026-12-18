//! `<devices>`: disks, cards, shared folders, display, sound, TPM and channels.
//! Never a `<hostdev>`: the profile type has no host device at all.

use super::out::Out;
use crate::error::XmlError;
use sysdeck_machine_spec::{
    CacheMode, Discard, Disk, DiskBus, DiskSource, GraphicsKind, GraphicsListen, HostPath,
    ImageFormat, MacSetting, NetKind, Network, Never, NicModel, Profile, Sound, TpmModel,
    TpmVersion, Video, VolumeName,
};

pub fn write(out: &mut Out, p: &Profile<Never>, home: &HostPath) -> Result<(), XmlError> {
    out.open("devices", &[])?;
    let (mut virtio, mut sata) = (0, 0);
    for disk in &p.disks {
        let target = match disk.bus {
            DiskBus::Virtio => letters("vd", &mut virtio),
            DiskBus::Sata | DiskBus::Scsi => letters("sd", &mut sata),
            DiskBus::Nvme => return Err(XmlError::Unsupported("an nvme disk")),
        };
        write_disk(out, p, disk, &target, home)?;
    }
    for card in &p.networks {
        write_interface(out, card)?;
    }
    for share in &p.shared_folders {
        let dir = share.host_path.resolve(home)?;
        out.open(
            "filesystem",
            &[("type", "mount"), ("accessmode", "passthrough")],
        )?;
        out.empty("driver", &[("type", "virtiofs")])?;
        out.empty("source", &[("dir", dir.as_str())])?;
        out.empty("target", &[("dir", share.tag.as_str())])?;
        if share.read_only {
            out.empty("readonly", &[])?;
        }
        out.close("filesystem")?;
    }
    write_display(out, p)?;
    write_peripherals(out, p)?;
    out.close("devices")
}

fn letters(prefix: &str, counter: &mut usize) -> String {
    let n = *counter;
    *counter += 1;
    let mut suffix = String::new();
    let mut rest = n;
    loop {
        suffix.insert(0, char::from(b'a' + (rest % 26) as u8));
        if rest < 26 {
            break;
        }
        rest = rest / 26 - 1;
    }
    format!("{prefix}{suffix}")
}

fn write_disk(
    out: &mut Out,
    p: &Profile<Never>,
    disk: &Disk,
    target: &str,
    home: &HostPath,
) -> Result<(), XmlError> {
    let (kind, source, format) = backing(p, disk, home)?;
    let device = if disk.cdrom { "cdrom" } else { "disk" };
    out.open("disk", &[("type", kind), ("device", device)])?;
    let mut driver = vec![
        ("name", "qemu"),
        ("type", format),
        ("cache", cache_name(disk.cache)),
    ];
    match disk.discard {
        Some(Discard::Unmap) => driver.push(("discard", "unmap")),
        Some(Discard::Ignore) => driver.push(("discard", "ignore")),
        None => {}
    }
    out.empty("driver", &driver)?;
    let attrs: Vec<(&str, &str)> = source.iter().map(|(k, v)| (*k, v.as_str())).collect();
    out.empty("source", &attrs)?;
    let bus = match disk.bus {
        DiskBus::Virtio => "virtio",
        DiskBus::Sata => "sata",
        DiskBus::Scsi => "scsi",
        DiskBus::Nvme => return Err(XmlError::Unsupported("an nvme disk")),
    };
    out.empty("target", &[("dev", target), ("bus", bus)])?;
    if disk.cdrom {
        out.empty("readonly", &[])?;
    }
    out.close("disk")
}

const fn cache_name(cache: CacheMode) -> &'static str {
    match cache {
        CacheMode::None => "none",
        CacheMode::Writethrough => "writethrough",
        CacheMode::Writeback => "writeback",
        CacheMode::Directsync => "directsync",
        CacheMode::Unsafe => "unsafe",
    }
}

fn write_interface(out: &mut Out, card: &Network) -> Result<(), XmlError> {
    let (kind, source): (&str, Vec<(&str, &str)>) = match (card.kind, &card.network, &card.device) {
        (NetKind::Nat, Some(network), _) => ("network", vec![("network", network.as_str())]),
        (NetKind::Bridge, _, Some(device)) => ("bridge", vec![("bridge", device.as_str())]),
        (NetKind::Macvtap, _, Some(device)) => {
            ("direct", vec![("dev", device.as_str()), ("mode", "bridge")])
        }
        _ => return Err(XmlError::Missing("network or device of a card")),
    };
    out.open("interface", &[("type", kind)])?;
    if let MacSetting::Fixed(mac) = card.mac {
        out.empty("mac", &[("address", &mac.to_string())])?;
    }
    out.empty("source", &source)?;
    let model = match card.model {
        NicModel::Virtio => "virtio",
        NicModel::E1000e => "e1000e",
        NicModel::Rtl8139 => "rtl8139",
    };
    out.empty("model", &[("type", model)])?;
    out.close("interface")
}

fn write_display(out: &mut Out, p: &Profile<Never>) -> Result<(), XmlError> {
    if let Some(graphics) = &p.graphics {
        let kind = match graphics.kind {
            GraphicsKind::Spice => "spice",
            GraphicsKind::Vnc => "vnc",
        };
        out.open("graphics", &[("type", kind), ("autoport", "yes")])?;
        match graphics.listen {
            GraphicsListen::Socket => out.empty("listen", &[("type", "socket")])?,
            GraphicsListen::Local => {
                out.empty("listen", &[("type", "address"), ("address", "127.0.0.1")])?;
            }
        }
        if graphics.gl {
            out.empty("gl", &[("enable", "yes")])?;
        }
        if graphics.kind == GraphicsKind::Spice {
            let copypaste = if p.channels.clipboard { "yes" } else { "no" };
            out.empty("clipboard", &[("copypaste", copypaste)])?;
            out.empty("filetransfer", &[("enable", "no")])?;
        }
        out.close("graphics")?;
    }
    let video = match p.video {
        Video::Virtio => "virtio",
        Video::Qxl => "qxl",
        Video::Vga => "vga",
    };
    out.open("video", &[])?;
    if p.graphics.is_some_and(|g| g.gl) {
        out.open("model", &[("type", video)])?;
        out.empty("acceleration", &[("accel3d", "yes")])?;
        out.close("model")?;
    } else {
        out.empty("model", &[("type", video)])?;
    }
    out.close("video")
}

fn write_peripherals(out: &mut Out, p: &Profile<Never>) -> Result<(), XmlError> {
    match p.sound {
        Some(Sound::Ich9) => out.empty("sound", &[("model", "ich9")])?,
        Some(Sound::Ac97) => out.empty("sound", &[("model", "ac97")])?,
        None => {}
    }
    for _ in 0..p.usb_redirect.get() {
        out.empty("redirdev", &[("bus", "usb"), ("type", "spicevmc")])?;
    }
    if let Some(tpm) = &p.firmware.tpm {
        let model = match tpm.model {
            TpmModel::Crb => "tpm-crb",
            TpmModel::Tis => "tpm-tis",
        };
        let version = match tpm.version {
            TpmVersion::V1_2 => "1.2",
            TpmVersion::V2_0 => "2.0",
        };
        out.open("tpm", &[("model", model)])?;
        out.empty("backend", &[("type", "emulator"), ("version", version)])?;
        out.close("tpm")?;
    }
    if p.channels.guest_agent {
        out.open("channel", &[("type", "unix")])?;
        out.empty(
            "target",
            &[("type", "virtio"), ("name", "org.qemu.guest_agent.0")],
        )?;
        out.close("channel")?;
    }
    if p.channels.clipboard && p.graphics.is_some_and(|g| g.kind == GraphicsKind::Spice) {
        out.open("channel", &[("type", "spicevmc")])?;
        out.empty(
            "target",
            &[("type", "virtio"), ("name", "com.redhat.spice.0")],
        )?;
        out.close("channel")?;
    }
    out.empty(
        "memballoon",
        &[("model", if p.memory.balloon { "virtio" } else { "none" })],
    )
}

type Backing = (&'static str, Vec<(&'static str, String)>, &'static str);

/// Where a disk lives: a volume of a pool (a new one is named after the machine and the disk)
/// or a file. The driver format follows the name; an unknown one is `raw`, never probed.
fn backing(p: &Profile<Never>, disk: &Disk, home: &HostPath) -> Result<Backing, XmlError> {
    let format_of = |name: &str| {
        if name.ends_with(".qcow2") {
            "qcow2"
        } else {
            "raw"
        }
    };
    let volume = |pool: &str, name: &str| -> Backing {
        let attrs = vec![("pool", pool.to_owned()), ("volume", name.to_owned())];
        ("volume", attrs, format_of(name))
    };
    Ok(match &disk.source {
        DiskSource::New(new) => {
            let extension = if new.format == ImageFormat::Qcow2 {
                "qcow2"
            } else {
                "raw"
            };
            let name = VolumeName::new(&format!("{}-{}.{extension}", p.name, disk.id))?;
            volume(new.pool.as_str(), name.as_str())
        }
        DiskSource::Volume(v) => volume(v.pool.as_str(), v.name.as_str()),
        DiskSource::File(file) => {
            let path = file.path.resolve(home)?;
            let attrs = vec![("file", path.as_str().to_owned())];
            ("file", attrs, format_of(path.as_str()))
        }
    })
}
