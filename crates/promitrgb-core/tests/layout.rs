use orgb_proto::Controller;
use promitrgb_core::backend::MockBackend;
use promitrgb_core::device::Device;
use promitrgb_core::layout::{LayoutSource, MatrixGrid, PhysicalLayout, layout_for};

const FIXTURE: &str = include_str!("../../../fixtures/g815.controllers.json");

fn g815() -> Device {
    let c: Controller = MockBackend::parse_devices(FIXTURE).unwrap().remove(0).1;
    Device::new(0, c)
}

fn key<'a>(
    l: &'a promitrgb_core::layout::DeviceLayout,
    d: &Device,
    name: &str,
) -> &'a promitrgb_core::layout::KeyRect {
    l.keys
        .iter()
        .find(|k| d.controller.leds[k.led].name == name)
        .unwrap_or_else(|| panic!("{name} not placed"))
}

#[test]
fn g815_ansi_is_a_real_keyboard() {
    let d = g815();
    let l = layout_for(&d, PhysicalLayout::Ansi);
    assert_eq!(l.source, "standard keyboard");
    // Every LED is either drawn or deliberately hidden, exactly once.
    let mut seen: Vec<usize> = l
        .keys
        .iter()
        .map(|k| k.led)
        .chain(l.hidden.iter().copied())
        .collect();
    seen.sort();
    assert_eq!(seen, (0..d.led_count()).collect::<Vec<_>>());
    // ISO-only keys hidden on ANSI.
    let hidden: Vec<&str> = l
        .hidden
        .iter()
        .map(|&i| d.controller.leds[i].name.as_str())
        .collect();
    assert_eq!(hidden, vec!["Key: #", "Key: \\ (ISO)"]);
    // Physical shape: Enter is wide, G-keys left of the main block, Escape above `.
    let enter = key(&l, &d, "Key: Enter");
    assert_eq!(enter.w, 2.25);
    let g1 = key(&l, &d, "Key: G1");
    let esc = key(&l, &d, "Key: Escape");
    let grave = key(&l, &d, "Key: `");
    assert!(g1.x < esc.x);
    assert_eq!(esc.x, grave.x);
    assert!(esc.y < grave.y);
    assert_eq!(g1.y, grave.y);
    // No two drawn keys overlap.
    for (i, a) in l.keys.iter().enumerate() {
        for b in &l.keys[i + 1..] {
            assert!(
                !a.intersects(b.x + 0.01, b.y + 0.01, b.x + b.w - 0.01, b.y + b.h - 0.01),
                "{} overlaps {}",
                a.label,
                b.label
            );
        }
    }
    // Hit testing.
    let space = key(&l, &d, "Key: Space");
    assert_eq!(
        l.key_at(space.x + 3., space.y + 0.5).unwrap().led,
        space.led
    );
    assert!(l.width > 22. && l.height > 6.);
}

#[test]
fn g815_iso_shows_iso_keys() {
    let d = g815();
    let l = layout_for(&d, PhysicalLayout::Iso);
    let hidden: Vec<&str> = l
        .hidden
        .iter()
        .map(|&i| d.controller.leds[i].name.as_str())
        .collect();
    assert_eq!(hidden, vec!["Key: \\ (ANSI)"]);
    assert_eq!(key(&l, &d, "Key: Enter").h, 2.);
}

#[test]
fn matrix_grid_places_every_mapped_led() {
    let d = g815();
    let l = MatrixGrid.layout(&d, PhysicalLayout::Ansi).unwrap();
    assert_eq!(l.keys.len(), 117);
    assert_eq!((l.width, l.height), (27., 7.));
}

#[test]
fn non_keyboards_fall_back() {
    let mut d = g815();
    for led in &mut d.controller.leds {
        led.name = "LED".into();
    }
    assert_eq!(layout_for(&d, PhysicalLayout::Ansi).source, "matrix map");
    d.controller.zones[0].matrix_map = None;
    let l = layout_for(&d, PhysicalLayout::Ansi);
    assert_eq!(l.source, "LED strip");
    assert_eq!(l.keys.len(), 117);
}
