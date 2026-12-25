//! `sysdeck-wm --gpu-report`: what each graphics card of the machine gives the compositor, to be
//! read by a person and sent to whoever works on it. The project says a card is supported only
//! once it was measured, and has measured two; this is the cheapest way for the rest to be
//! measured. It opens the **render nodes** only, so it needs no session and does not take the
//! screen from anyone: it can be run inside the session that is on.

use std::error::Error;
use std::fs::{self, OpenOptions};
use std::os::fd::OwnedFd;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use sysdeck_compositor::backend::allocator::gbm::GbmDevice;
use sysdeck_compositor::backend::drm::{DrmDeviceFd, DrmNode};
use sysdeck_compositor::backend::renderer::gles::GlesRenderer;
use sysdeck_compositor::backend::renderer::multigpu::GpuManager;
use sysdeck_compositor::backend::renderer::multigpu::gbm::GbmGlesBackend;
use sysdeck_compositor::utils::DeviceFd;
use sysdeck_compositor::wayland::drm_syncobj::supports_syncobj_eventfd;

use facts::{Facts, Finding, Level};

mod connectors;
mod facts;
mod screens;

/// Where the render nodes are.
const NODES: &str = "/dev/dri";

/// The nodes of a folder whose name is `prefix` and then a number, in order.
fn nodes_named(folder: &Path, prefix: &str) -> Vec<PathBuf> {
    let mut nodes: Vec<PathBuf> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .and_then(|name| name.strip_prefix(prefix))
                .is_some_and(|rest| !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()))
        })
        .collect();
    nodes.sort();
    nodes
}

/// The render nodes of the machine, in order.
fn render_nodes(folder: &Path) -> Vec<PathBuf> {
    nodes_named(folder, "renderD")
}

/// The nodes of the cards, which the monitors are plugged into.
fn card_nodes(folder: &Path) -> Vec<PathBuf> {
    nodes_named(folder, "card")
}

/// The driver of the kernel behind a node, and, for NVIDIA, which of its two kinds.
fn driver_of_node(node: &Path) -> (Option<String>, Option<String>) {
    let name = node
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("");
    let link = Path::new("/sys/class/drm").join(name).join("device/driver");
    let driver = fs::read_link(link)
        .ok()
        .and_then(|link| facts::driver_of(&link));
    let flavor = (driver.as_deref() == Some("nvidia"))
        .then(|| fs::read_to_string("/proc/driver/nvidia/version").ok())
        .flatten()
        .and_then(|text| text.lines().next().map(facts::nvidia_flavor))
        .map(str::to_owned);
    (driver, flavor)
}

/// Opens the card, makes a context of the renderer the compositor uses, and asks it.
fn probe(node: &Path) -> Result<Facts, Box<dyn Error>> {
    let file = OpenOptions::new().read(true).write(true).open(node)?;
    let card = DrmDeviceFd::new(DeviceFd::from(OwnedFd::from(file)));
    let explicit_sync = supports_syncobj_eventfd(&card);
    let gbm = GbmDevice::new(card.clone())?;
    let id = DrmNode::from_file(&card)?;
    let mut gpus = GpuManager::new(GbmGlesBackend::<GlesRenderer, DrmDeviceFd>::default())?;
    gpus.as_mut().add_node(id, gbm)?;
    let mut renderer = gpus.single_renderer(&id)?;
    let renderer: &mut GlesRenderer = renderer.as_mut();
    let context = renderer.egl_context();
    let display = context.display();
    let (driver, flavor) = driver_of_node(node);
    Ok(Facts {
        node: node.display().to_string(),
        driver,
        flavor,
        egl_version: display.get_egl_version(),
        egl_extensions: display.extensions().to_vec(),
        drawn: facts::summarize(context.dmabuf_render_formats().iter().copied()),
        textured: context.dmabuf_texture_formats().iter().count(),
        explicit_sync,
    })
}

fn mark(level: Level) -> &'static str {
    match level {
        Level::Fine => "ok     ",
        Level::Warn => "warn   ",
        Level::Missing => "MISSING",
    }
}

/// What is said of one card.
fn render(facts: &Facts, found: &[Finding]) -> String {
    let driver = facts.driver.as_deref().unwrap_or("unknown");
    let flavor = facts
        .flavor
        .as_deref()
        .map_or(String::new(), |flavor| format!(" ({flavor})"));
    let measured = match facts::measured_on(facts) {
        Some(machine) => format!("measured by the project on: {machine}"),
        None => "NOT measured by the project yet: please send this report".to_owned(),
    };
    let mut text = format!(
        "== {} ==\ndriver: {driver}{flavor}; {measured}\nEGL {}.{}, {} extensions\n",
        facts.node,
        facts.egl_version.0,
        facts.egl_version.1,
        facts.egl_extensions.len()
    );
    text.push_str("draws in (dmabuf):\n");
    let (listed, others): (Vec<_>, Vec<_>) = facts
        .drawn
        .iter()
        .partition(|line| facts::known_name(line.format).is_some());
    for line in listed {
        let linear = if line.linear { ", linear too" } else { "" };
        text.push_str(&format!(
            "  {}: {} modifiers{linear}\n",
            facts::name(line.format),
            line.modifiers
        ));
    }
    if !others.is_empty() {
        text.push_str(&format!("  and {} other formats\n", others.len()));
    }
    text.push_str(&format!(
        "takes as textures: {} formats\nexplicit sync: {}\nchecks:\n",
        facts.textured,
        if facts.explicit_sync { "yes" } else { "no" }
    ));
    for finding in found {
        text.push_str(&format!("  {} {}\n", mark(finding.level), finding.text));
    }
    text
}

/// What each monitor that is plugged in says of color, and whether HDR could be shown on it. It
/// does not decide whether a card can run the compositor, so it never changes the exit code.
fn print_screens(cards: &[PathBuf]) {
    println!("== screens ==");
    for card in cards {
        match connectors::read(card) {
            Ok(found) if found.is_empty() => {
                println!("{}: no monitor is plugged in\n", card.display())
            }
            Ok(found) => found
                .iter()
                .for_each(|screen| println!("{}", screens::render(screen))),
            Err(error) => println!("{}: could not be asked: {error}\n", card.display()),
        }
    }
}

/// Writes the report of every card, and says whether all of them can run the compositor.
pub fn run() -> ExitCode {
    let kernel = fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default();
    println!(
        "sysdeck-wm {} on kernel {}",
        crate::build_info::VERSION.summary(),
        kernel.trim()
    );
    let nodes = render_nodes(Path::new(NODES));
    if nodes.is_empty() {
        println!("there is no render node in {NODES}: no graphics card for the compositor");
        return ExitCode::FAILURE;
    }
    let mut all_fit = true;
    for node in nodes {
        match probe(&node) {
            Ok(facts) => {
                let found = facts::findings(&facts);
                all_fit &= found.iter().all(|found| found.level != Level::Missing);
                println!("{}", render(&facts, &found));
            }
            Err(error) => {
                all_fit = false;
                println!("== {} ==\ncould not be asked: {error}\n", node.display());
            }
        }
    }
    print_screens(&card_nodes(Path::new(NODES)));
    if all_fit {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
