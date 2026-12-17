use orgb_proto::Controller;
use promitrgb_core::backend::MockBackend;
use promitrgb_core::device::Device;
use promitrgb_core::layout::{LayoutSource, PhysicalLayout, layout_for, layout_with};
use promitrgb_core::layout_file::{LayoutFile, LayoutFiles};

const FIXTURE: &str = include_str!("../../../fixtures/g815.controllers.json");

fn g815() -> Device {
    let c: Controller = MockBackend::parse_devices(FIXTURE).unwrap().remove(0).1;
    Device::new(0, c)
}

fn temp_dir(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("promitrgb-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

#[test]
fn exported_layout_reproduces_the_generated_one() {
    let d = g815();
    let generated = layout_for(&d, PhysicalLayout::Ansi);
    let file = LayoutFile::from_layout(&d, &generated, PhysicalLayout::Ansi);
    let dir = temp_dir("export");
    let path = LayoutFiles::save(&dir, "g815", &file).unwrap();
    let files = LayoutFiles::load(&dir);
    assert!(files.errors.is_empty());
    let from_file = files
        .layout(&d, PhysicalLayout::Ansi)
        .expect("file matches the G815");
    assert_eq!(from_file.source, "layout file");
    assert_eq!(from_file.file.as_deref(), Some(path.as_path()));
    assert_eq!(from_file.keys, generated.keys);
    assert_eq!(from_file.hidden, generated.hidden);
    // It was saved for ANSI only.
    assert!(files.layout(&d, PhysicalLayout::Iso).is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn unplaced_leds_are_hidden_and_images_resolve_next_to_the_file() {
    let d = g815();
    let mut file = LayoutFile::from_layout(
        &d,
        &layout_for(&d, PhysicalLayout::Ansi),
        PhysicalLayout::Ansi,
    );
    file.physical = None;
    file.image = Some("board.png".into());
    file.key_opacity = 3.0;
    file.keys
        .retain(|k| k.led == "Key: Escape" || k.led == "Logo");
    file.keys.push(promitrgb_core::layout_file::KeyEntry {
        led: "Key: Nonexistent".into(),
        x: 0.,
        y: 0.,
        w: 1.,
        h: 1.,
        label: Some("?".into()),
    });
    let dir = temp_dir("partial");
    LayoutFiles::save(&dir, "partial", &file).unwrap();
    std::fs::write(dir.join("broken.json"), "{ not json").unwrap();
    let files = LayoutFiles::load(&dir);
    assert_eq!(
        files.errors.len(),
        1,
        "the broken file is reported, not fatal"
    );
    let l = layout_with(&[&files], &d, PhysicalLayout::Iso);
    assert_eq!(l.keys.len(), 2, "unknown LED names are skipped");
    assert_eq!(l.hidden.len(), d.led_count() - 2);
    assert_eq!(l.background, Some(dir.join("board.png")));
    assert_eq!(l.key_opacity, 1.0, "opacity is clamped");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn files_for_other_devices_are_ignored() {
    let d = g815();
    let mut file = LayoutFile::from_layout(
        &d,
        &layout_for(&d, PhysicalLayout::Ansi),
        PhysicalLayout::Ansi,
    );
    file.device.led_count += 1;
    let dir = temp_dir("other");
    LayoutFiles::save(&dir, "other", &file).unwrap();
    let files = LayoutFiles::load(&dir);
    assert_eq!(
        layout_with(&[&files], &d, PhysicalLayout::Ansi).source,
        "standard keyboard"
    );
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        LayoutFiles::load(&dir).files.is_empty(),
        "a missing folder is no files"
    );
}
