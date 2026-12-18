//! `<devices>`: what the schema can hold. A device that does not fit stays unconsumed, whole,
//! so the report lists it; nothing is guessed.

use super::storage::{disk, filesystem, interface};
use crate::error::XmlError;
use crate::tree::Node;
use sysdeck_machine_spec::{
    Channels, Disk, Graphics, GraphicsKind, GraphicsListen, Network, Ranged, SharedFolder, Sound,
    Tpm, TpmModel, TpmVersion, UsbChannels, Video,
};

#[derive(Default)]
pub struct Devices {
    pub disks: Vec<Disk>,
    pub networks: Vec<Network>,
    pub shared_folders: Vec<SharedFolder>,
    pub graphics: Option<Graphics>,
    pub video: Video,
    pub sound: Option<Sound>,
    pub usb_redirect: UsbChannels,
    pub tpm: Option<Tpm>,
    pub channels: Channels,
    pub balloon: bool,
}

/// Maps each device with `f` on a copy; the copy replaces the node only when it all mapped.
fn each<T>(parent: &mut Node, name: &str, f: impl Fn(&mut Node) -> Option<T>) -> Vec<T> {
    let mut found = Vec::new();
    for node in parent
        .children
        .iter_mut()
        .filter(|c| !c.taken && c.name == name)
    {
        let mut copy = node.clone();
        if let Some(item) = f(&mut copy) {
            copy.taken = true;
            *node = copy;
            found.push(item);
        }
    }
    found
}

pub fn map(domain: &mut Node) -> Result<Devices, XmlError> {
    let Some(devices) = domain.take_child("devices") else {
        return Ok(Devices::default());
    };
    let mut out = Devices {
        disks: each(devices, "disk", disk),
        networks: each(devices, "interface", interface),
        shared_folders: each(devices, "filesystem", filesystem),
        ..Devices::default()
    };
    let (graphics, clipboard) = each(devices, "graphics", graphics)
        .into_iter()
        .next()
        .unzip();
    let gl = graphics.is_some_and(|g: Graphics| g.gl);
    out.graphics = graphics;
    out.video = each(devices, "video", |n| video(n, gl))
        .into_iter()
        .next()
        .unwrap_or_default();
    out.sound = each(devices, "sound", sound).into_iter().next();
    let redirs = each(devices, "redirdev", |n| redirdev(n).then_some(()));
    let limited = redirs.len().min(4);
    out.usb_redirect = Ranged::new(u32::try_from(limited).map_err(|_| XmlError::Invalid("usb"))?)?;
    out.tpm = each(devices, "tpm", tpm).into_iter().next();
    out.channels.guest_agent = !each(devices, "channel", guest_agent).is_empty();
    if clipboard == Some(true) {
        out.channels.clipboard = take_clipboard_channel(devices);
    }
    out.balloon = each(devices, "memballoon", balloon).first() == Some(&true);
    Ok(out)
}

/// The graphics and whether the guest may copy and paste through them.
fn graphics(n: &mut Node) -> Option<(Graphics, bool)> {
    let kind = match n.take_attr("type")?.as_str() {
        "spice" => GraphicsKind::Spice,
        "vnc" => GraphicsKind::Vnc,
        _ => return None,
    };
    n.take_attr("autoport");
    let listen = n.take_child("listen")?;
    let listen = match listen.take_attr("type")?.as_str() {
        "socket" => GraphicsListen::Socket,
        "address" if listen.take_attr("address")? == "127.0.0.1" => GraphicsListen::Local,
        _ => return None,
    };
    let gl = match n.take_child("gl") {
        Some(gl) => gl.take_attr("enable")? == "yes",
        None => false,
    };
    let mut clipboard = false;
    if kind == GraphicsKind::Spice {
        clipboard = n.take_child("clipboard")?.take_attr("copypaste")? == "yes";
        (n.take_child("filetransfer")?.take_attr("enable")? == "no").then_some(())?;
    }
    Some((Graphics { kind, listen, gl }, clipboard))
}

fn take_clipboard_channel(devices: &mut Node) -> bool {
    let spicevmc = each(devices, "channel", |n| {
        (n.take_attr("type")? == "spicevmc").then_some(())?;
        let target = n.take_child("target")?;
        (target.take_attr("type")? == "virtio").then_some(())?;
        (target.take_attr("name")? == "com.redhat.spice.0").then_some(())
    });
    !spicevmc.is_empty()
}

fn video(video: &mut Node, gl: bool) -> Option<Video> {
    let model = video.take_child("model")?;
    let kind = match model.take_attr("type")?.as_str() {
        "virtio" => Video::Virtio,
        "qxl" => Video::Qxl,
        "vga" => Video::Vga,
        _ => return None,
    };
    let acceleration = model.children.iter_mut().find(|c| c.name == "acceleration");
    if let Some(acceleration) = acceleration
        && gl
        && acceleration.attr("accel3d") == Some("yes")
    {
        acceleration.take_attr("accel3d");
        acceleration.taken = true;
    }
    Some(kind)
}

fn sound(n: &mut Node) -> Option<Sound> {
    match n.take_attr("model")?.as_str() {
        "ich9" => Some(Sound::Ich9),
        "ac97" => Some(Sound::Ac97),
        _ => None,
    }
}

fn redirdev(n: &mut Node) -> bool {
    n.take_attr("bus").as_deref() == Some("usb")
        && n.take_attr("type").as_deref() == Some("spicevmc")
}

fn tpm(n: &mut Node) -> Option<Tpm> {
    let model = match n.take_attr("model")?.as_str() {
        "tpm-crb" => TpmModel::Crb,
        "tpm-tis" => TpmModel::Tis,
        _ => return None,
    };
    let backend = n.take_child("backend")?;
    (backend.take_attr("type")? == "emulator").then_some(())?;
    let version = match backend.take_attr("version")?.as_str() {
        "1.2" => TpmVersion::V1_2,
        "2.0" => TpmVersion::V2_0,
        _ => return None,
    };
    Some(Tpm { model, version })
}

fn guest_agent(n: &mut Node) -> Option<()> {
    (n.take_attr("type")? == "unix").then_some(())?;
    let target = n.take_child("target")?;
    (target.take_attr("type")? == "virtio").then_some(())?;
    (target.take_attr("name")? == "org.qemu.guest_agent.0").then_some(())
}

fn balloon(n: &mut Node) -> Option<bool> {
    match n.take_attr("model")?.as_str() {
        "virtio" => Some(true),
        "none" => Some(false),
        _ => None,
    }
}
