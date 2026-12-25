//! A panel whose primaries are wider than sRGB shows what is meant for sRGB too strong. The
//! card can correct it on what it sends: a table that makes the levels linear, a matrix, and the
//! table of gamma (which `color.rs` makes to encode them again), at no cost of drawing
//! (`sysdeck-color`, `gamut`).
//!
//! **It is asked for** (`SYSDECK_WM_GAMUT=1`), because it was written without a monitor that
//! could show whether the card of each driver does what its properties say. It is also only
//! right when the monitor is in its native mode: one that clamps itself to sRGB would be
//! corrected twice.

use std::env;
use std::io;

use sysdeck_color::{Display, Matrix, decoding, gamut_matrix, matrix_words};
use sysdeck_compositor::backend::drm::DrmDevice;
use sysdeck_compositor::reexports::drm::control::atomic::AtomicModeReq;
use sysdeck_compositor::reexports::drm::control::{AtomicCommitFlags, Device, crtc, property};

use super::Tty;

const ASKED_FOR: &str = "SYSDECK_WM_GAMUT";

/// The matrix to put in front of the gamma of a monitor, if it was asked for and its panel
/// says what makes it worth it.
pub fn plan(display: Option<&Display>) -> Option<Matrix> {
    let asked = env::var_os(ASKED_FOR).is_some_and(|value| value == "1");
    let primaries = display?.primaries?;
    asked.then(|| gamut_matrix(&primaries)).flatten()
}

/// One entry of a table of the card (`struct drm_color_lut`).
#[derive(Clone, Copy)]
#[repr(C)]
struct Entry {
    red: u16,
    green: u16,
    blue: u16,
    reserved: u16,
}

fn crtc_property(
    drm: &DrmDevice,
    crtc: crtc::Handle,
    name: &str,
) -> Option<(property::Handle, u64)> {
    let set = drm.get_properties(crtc).ok()?;
    let (ids, values) = set.as_props_and_values();
    ids.iter().zip(values).take(128).find_map(|(id, value)| {
        let info = drm.get_property(*id).ok()?;
        (info.name().to_bytes() == name.as_bytes()).then_some((*id, *value))
    })
}

fn blob_of<const N: usize>(drm: &DrmDevice, table: &[u16]) -> io::Result<property::Value<'static>> {
    let mut entries = [Entry {
        red: 0,
        green: 0,
        blue: 0,
        reserved: 0,
    }; N];
    for (entry, level) in entries.iter_mut().zip(table) {
        (entry.red, entry.green, entry.blue) = (*level, *level, *level);
    }
    drm.create_property_blob(&entries)
}

/// The sizes of table the cards have.
fn table_blob(drm: &DrmDevice, table: &[u16]) -> io::Result<property::Value<'static>> {
    match table.len() {
        256 => blob_of::<256>(drm, table),
        512 => blob_of::<512>(drm, table),
        1024 => blob_of::<1024>(drm, table),
        2048 => blob_of::<2048>(drm, table),
        4096 => blob_of::<4096>(drm, table),
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "a size of table no card has",
        )),
    }
}

/// Sets the table and the matrix of the controller, in a commit that changes nothing else.
fn commit(
    drm: &DrmDevice,
    crtc: crtc::Handle,
    degamma: property::Handle,
    matrix: property::Handle,
    values: (property::Value<'_>, property::Value<'_>),
) -> io::Result<()> {
    let mut request = AtomicModeReq::new();
    request.add_property(crtc, degamma, values.0);
    request.add_property(crtc, matrix, values.1);
    drm.atomic_commit(AtomicCommitFlags::empty(), request)
}

fn destroy(drm: &DrmDevice, value: property::Value<'_>) {
    if let property::Value::Blob(id) = value {
        let _ = drm.destroy_property_blob(id);
    }
}

fn put(drm: &DrmDevice, crtc: crtc::Handle, matrix: &Matrix) -> io::Result<()> {
    let missing = || io::Error::new(io::ErrorKind::Unsupported, "the controller has no matrix");
    let (degamma, _) = crtc_property(drm, crtc, "DEGAMMA_LUT").ok_or_else(missing)?;
    let (ctm, _) = crtc_property(drm, crtc, "CTM").ok_or_else(missing)?;
    let (_, size) = crtc_property(drm, crtc, "DEGAMMA_LUT_SIZE").ok_or_else(missing)?;
    let table = usize::try_from(size)
        .ok()
        .and_then(decoding)
        .ok_or_else(missing)?;
    let table = table_blob(drm, &table)?;
    let words = drm.create_property_blob(&matrix_words(matrix));
    let result = match &words {
        Ok(words) => commit(drm, crtc, degamma, ctm, (table, *words)),
        Err(error) => Err(io::Error::new(error.kind(), error.to_string())),
    };
    destroy(drm, table);
    if let Ok(words) = words {
        destroy(drm, words);
    }
    result
}

/// Takes the table and the matrix off the controller: the card keeps them after we are gone.
pub(super) fn clear(drm: &DrmDevice, crtc: crtc::Handle) {
    let (Some((degamma, _)), Some((ctm, _))) = (
        crtc_property(drm, crtc, "DEGAMMA_LUT"),
        crtc_property(drm, crtc, "CTM"),
    ) else {
        return;
    };
    let _ = commit(
        drm,
        crtc,
        degamma,
        ctm,
        (property::Value::Blob(0), property::Value::Blob(0)),
    );
}

impl Tty {
    /// Puts the correction in front of the gamma of each monitor that is to have it and has not.
    /// One the card refuses is left as it was.
    pub(super) fn set_gamuts(&mut self) {
        for monitor in &mut self.monitors {
            // The matrix is of no use without a table of gamma to encode again after it.
            let has_table = self
                .outputs
                .device()
                .get_crtc(monitor.crtc)
                .is_ok_and(|info| info.gamma_length() >= 2);
            let (Some(matrix), false, true) = (monitor.gamut, monitor.corrected, has_table) else {
                continue;
            };
            match put(self.outputs.device(), monitor.crtc, &matrix) {
                Ok(()) => monitor.corrected = true,
                Err(error) => {
                    eprintln!(
                        "sysdeck-wm: the colors of {} were not corrected: {error}",
                        monitor.output.name()
                    );
                    monitor.gamut = None;
                }
            }
        }
    }

    pub(super) fn clear_gamuts(&mut self) {
        for monitor in self.monitors.iter_mut().filter(|monitor| monitor.corrected) {
            clear(self.outputs.device(), monitor.crtc);
            monitor.corrected = false;
        }
    }
}
