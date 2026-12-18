use orgb_proto::Controller;
use promitrgb_core::backend::MockBackend;
use promitrgb_core::device::Device;
use promitrgb_core::layout::{
    CAPTION_HEIGHT, LayoutSource, MatrixGrid, PhysicalLayout, layout_for,
};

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

const HUB: &str = include_str!("../../../fixtures/icue-link-hub.controllers.json");

fn hub() -> Device {
    let c: Controller = MockBackend::parse_devices(HUB).unwrap().remove(0).1;
    Device::new(0, c)
}

#[test]
fn multi_zone_matrices_get_a_captioned_block_each() {
    let d = hub();
    let l = layout_for(&d, PhysicalLayout::Ansi);
    assert_eq!(l.source, "matrix map");
    assert_eq!(l.keys.len(), d.led_count());
    assert_eq!(l.blocks.len(), d.controller.zones.len());
    for (b, z) in l.blocks.iter().zip(&d.controller.zones) {
        assert_eq!(b.caption, z.name);
        assert_eq!(b.keys.len(), z.leds_count as usize);
        // Keys sit inside their block, under the caption.
        for k in &l.keys[b.keys.clone()] {
            assert!(k.x >= b.x && k.x + k.w <= b.x + b.w + 0.01);
            assert!(k.y >= b.y + CAPTION_HEIGHT && k.y + k.h <= b.y + b.h + 0.01);
        }
    }
    // Generic "LED n" names are labelled with the number.
    assert!(l.keys.iter().all(|k| k.label.parse::<u32>().is_ok()));
}

#[test]
fn wrapping_packs_blocks_into_rows() {
    let d = hub();
    let stacked = layout_for(&d, PhysicalLayout::Ansi);
    let widest = stacked.blocks.iter().map(|b| b.w).fold(0., f32::max);
    let l = stacked.wrapped(48.);
    assert!(l.width <= 48. && l.width >= widest);
    assert!(l.height < stacked.height);
    // Blocks keep their keys: same offsets from the block origin as before.
    for (a, b) in stacked.blocks.iter().zip(&l.blocks) {
        for i in a.keys.clone() {
            let (k0, k1) = (&stacked.keys[i], &l.keys[i]);
            assert!(((k0.x - a.x) - (k1.x - b.x)).abs() < 1e-3);
            assert!(((k0.y - a.y) - (k1.y - b.y)).abs() < 1e-3);
        }
    }
    // No two blocks overlap.
    for (i, a) in l.blocks.iter().enumerate() {
        for b in &l.blocks[i + 1..] {
            let apart =
                a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y;
            assert!(apart, "{} overlaps {}", a.caption, b.caption);
        }
    }
    // Too narrow for any two: one block per row, the same as stacked.
    assert_eq!(stacked.wrapped(1.).height, stacked.height);
}

#[test]
fn single_zone_devices_have_no_blocks() {
    let mut d = g815();
    for led in &mut d.controller.leds {
        led.name = "LED".into();
    }
    let l = layout_for(&d, PhysicalLayout::Ansi);
    assert!(l.blocks.is_empty());
    assert_eq!(l.wrapped(10.), l);
}
