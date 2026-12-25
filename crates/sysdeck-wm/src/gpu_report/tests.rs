use sysdeck_compositor::backend::allocator::Fourcc;

use super::facts::{FormatLine, findings};
use super::*;

fn facts() -> Facts {
    Facts {
        node: "/dev/dri/renderD128".to_owned(),
        driver: Some("amdgpu".to_owned()),
        egl_version: (1, 5),
        egl_extensions: vec!["EGL_KHR_fence_sync".to_owned()],
        drawn: vec![FormatLine {
            format: Fourcc::Xrgb8888,
            modifiers: 12,
            linear: true,
        }],
        textured: 40,
        ..Facts::default()
    }
}

#[test]
fn a_card_the_project_has_not_measured_is_asked_to_be_reported() {
    let facts = facts();
    let text = render(&facts, &findings(&facts));
    assert!(text.starts_with("== /dev/dri/renderD128 =="), "{text}");
    assert!(
        text.contains("driver: amdgpu; NOT measured by the project yet"),
        "{text}"
    );
    assert!(text.contains("EGL 1.5, 1 extensions"), "{text}");
    assert!(
        text.contains("Xrgb8888: 12 modifiers, linear too"),
        "{text}"
    );
    assert!(text.contains("takes as textures: 40 formats"), "{text}");
    assert!(text.contains("explicit sync: no"), "{text}");
}

#[test]
fn what_is_missing_is_marked_so_that_it_is_seen() {
    let facts = facts();
    let text = render(&facts, &findings(&facts));
    // The card above draws in no Argb8888, which the compositor needs.
    assert!(text.contains("MISSING cannot draw in Argb8888"), "{text}");
    assert!(
        text.contains("warn    EGL_ANDROID_native_fence_sync"),
        "{text}"
    );
}

#[test]
fn the_flavor_of_nvidia_is_said_after_the_driver() {
    let mut facts = facts();
    facts.driver = Some("nvidia".to_owned());
    facts.flavor = Some("Open Kernel Module".to_owned());
    let text = render(&facts, &findings(&facts));
    assert!(
        text.contains("driver: nvidia (Open Kernel Module); measured by the project on: GeForce"),
        "{text}"
    );
}

#[test]
fn only_the_render_nodes_of_a_folder_are_taken_in_order() {
    let folder = std::env::temp_dir().join(format!("sysdeck-gpu-report-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    for name in ["renderD129", "card0", "renderD128", "by-path"] {
        fs::write(folder.join(name), "").unwrap();
    }
    let nodes = render_nodes(&folder);
    let names: Vec<_> = nodes
        .iter()
        .filter_map(|node| node.file_name()?.to_str())
        .collect();
    assert_eq!(names, ["renderD128", "renderD129"]);
    let _ = fs::remove_dir_all(&folder);
    assert!(
        render_nodes(&folder).is_empty(),
        "a folder that is not there has none"
    );
}

#[test]
fn the_formats_of_video_are_counted_and_not_listed() {
    let mut facts = facts();
    facts.drawn.push(FormatLine {
        format: Fourcc::Nv12,
        modifiers: 1,
        linear: false,
    });
    facts.drawn.push(FormatLine {
        format: Fourcc::Yuv420,
        modifiers: 1,
        linear: false,
    });
    let text = render(&facts, &findings(&facts));
    assert!(text.contains("and 2 other formats"), "{text}");
    assert!(!text.contains("NV12"), "{text}");
}
