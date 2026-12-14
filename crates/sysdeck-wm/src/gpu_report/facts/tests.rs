use std::path::PathBuf;

use super::*;

fn format(code: Fourcc, modifier: Modifier) -> Format {
    Format { code, modifier }
}

fn line(format: Fourcc, modifiers: usize, linear: bool) -> FormatLine {
    FormatLine {
        format,
        modifiers,
        linear,
    }
}

/// A card that has all that the compositor asks for.
fn complete() -> Facts {
    Facts {
        node: "/dev/dri/renderD128".to_owned(),
        driver: Some("xe".to_owned()),
        egl_extensions: vec![
            "EGL_EXT_image_dma_buf_import_modifiers".to_owned(),
            "EGL_ANDROID_native_fence_sync".to_owned(),
        ],
        drawn: vec![
            line(Fourcc::Argb8888, 5, true),
            line(Fourcc::Xrgb8888, 5, true),
        ],
        explicit_sync: true,
        ..Facts::default()
    }
}

fn levels(facts: &Facts) -> Vec<Level> {
    findings(facts).iter().map(|found| found.level).collect()
}

#[test]
fn the_formats_are_grouped_by_code_with_their_modifiers_counted_and_linear_noted() {
    let lines = summarize([
        format(Fourcc::Xrgb8888, Modifier::Linear),
        format(Fourcc::Argb8888, Modifier::Invalid),
        format(Fourcc::Xrgb8888, Modifier::Invalid),
        format(Fourcc::Xrgb8888, Modifier::Unrecognized(7)),
    ]);
    assert_eq!(
        lines,
        [
            line(Fourcc::Argb8888, 1, false),
            line(Fourcc::Xrgb8888, 3, true)
        ]
    );
}

#[test]
fn a_card_that_offers_nothing_has_no_lines() {
    assert!(summarize([]).is_empty());
}

#[test]
fn a_card_with_all_it_needs_has_nothing_to_warn_of() {
    assert!(
        levels(&complete())
            .iter()
            .all(|level| *level == Level::Fine)
    );
}

#[test]
fn a_card_that_cannot_draw_in_a_format_of_the_windows_is_missing_it() {
    let mut facts = complete();
    facts.drawn = vec![line(Fourcc::Argb8888, 5, true)];
    let found = findings(&facts);
    assert!(
        found
            .iter()
            .any(|found| { found.level == Level::Missing && found.text.contains("Xrgb8888") })
    );
    assert_eq!(
        found
            .iter()
            .filter(|found| found.level == Level::Missing)
            .count(),
        1
    );
}

#[test]
fn a_format_that_is_only_linear_is_a_warning_and_not_a_lack() {
    let mut facts = complete();
    facts.drawn = vec![
        line(Fourcc::Argb8888, 1, true),
        line(Fourcc::Xrgb8888, 1, true),
    ];
    assert!(levels(&facts).contains(&Level::Warn));
    assert!(!levels(&facts).contains(&Level::Missing));
}

#[test]
fn what_the_driver_does_not_have_is_said_for_each_thing() {
    let mut facts = complete();
    facts.egl_extensions.clear();
    facts.explicit_sync = false;
    let warnings: Vec<String> = findings(&facts)
        .into_iter()
        .filter(|found| found.level == Level::Warn)
        .map(|found| found.text)
        .collect();
    assert_eq!(warnings.len(), 3, "{warnings:?}");
    assert!(warnings.iter().any(|text| text.contains("modifiers")));
    assert!(warnings.iter().any(|text| text.contains("fence_sync")));
    assert!(warnings.iter().any(|text| text.contains("explicit sync")));
}

#[test]
fn the_driver_is_the_name_the_link_points_to() {
    assert_eq!(
        driver_of(&PathBuf::from("../../../../bus/pci/drivers/amdgpu")).as_deref(),
        Some("amdgpu")
    );
    assert_eq!(driver_of(&PathBuf::from("/")), None);
}

#[test]
fn the_open_modules_of_nvidia_are_told_from_the_proprietary_driver() {
    let open = "NVRM version: NVIDIA UNIX Open Kernel Module for x86_64  580.95.05";
    let closed = "NVRM version: NVIDIA UNIX x86_64 Kernel Module  580.95.05";
    assert_eq!(nvidia_flavor(open), "Open Kernel Module");
    assert_eq!(nvidia_flavor(closed), "proprietary");
}

#[test]
fn only_what_was_measured_is_said_to_be() {
    let with = |driver: &str, flavor: Option<&str>| {
        measured_on(&Facts {
            driver: Some(driver.to_owned()),
            flavor: flavor.map(str::to_owned),
            ..Facts::default()
        })
    };
    assert!(with("xe", None).is_some());
    assert!(with("nvidia", Some("Open Kernel Module")).is_some());
    assert_eq!(with("nvidia", Some("proprietary")), None);
    assert_eq!(with("nvidia", None), None);
    for other in ["amdgpu", "i915", "nouveau", "virtio_gpu"] {
        assert_eq!(with(other, None), None, "{other}");
    }
    assert_eq!(measured_on(&Facts::default()), None);
}
