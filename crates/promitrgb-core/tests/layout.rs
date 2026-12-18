use orgb_proto::Controller;
use promitrgb_core::backend::MockBackend;
use promitrgb_core::device::Device;
use promitrgb_core::layout::{
    CAPTION_HEIGHT, LayoutSource, MatrixGrid, PhysicalLayout, key_groups, layout_for,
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
fn one_block_at_a_time() {
    let d = hub();
    let all = layout_for(&d, PhysicalLayout::Ansi);
    for (i, b) in all.blocks.iter().enumerate() {
        let one = all.block_only(i);
        assert!(one.blocks.is_empty());
        let leds: Vec<usize> = one.keys.iter().map(|k| k.led).collect();
        let want: Vec<usize> = all.keys[b.keys.clone()].iter().map(|k| k.led).collect();
        assert_eq!(leds, want);
        // Drawn from the origin, caption gone, the zone's own size.
        assert!(one.keys.iter().all(|k| k.x >= 0. && k.y >= -1e-3));
        assert!(one.width <= b.w + 1e-3 && one.height <= b.h - CAPTION_HEIGHT + 1e-3);
    }
    // Past the end: the whole layout.
    assert_eq!(all.block_only(all.blocks.len()), all);
}

#[test]
fn block_names_drop_the_shared_words() {
    let d = hub();
    let names = layout_for(&d, PhysicalLayout::Ansi).block_names();
    assert_eq!(names[0], "RX RGB 1");
    assert_eq!(names[1], "H150i RGB");
    assert_eq!(names[2], "COOLER PUMP LCD");
    assert_eq!(names[3], "QX RGB 1");
}

#[test]
fn single_zone_devices_have_no_blocks() {
    let mut d = g815();
    for led in &mut d.controller.leds {
        led.name = "LED".into();
    }
    let l = layout_for(&d, PhysicalLayout::Ansi);
    assert!(l.blocks.is_empty());
    assert_eq!(l.block_only(0), l);
    assert!(l.block_names().is_empty());
}

#[test]
fn segments_cover_their_zone_leds() {
    let d = hub();
    let starts = d.controller.zone_start_indices();
    // Zone 3 is the first QX fan: four rings, back to back.
    let parts = d.segments(Some(3));
    let names: Vec<&str> = parts.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(
        names,
        ["Intake ring", "Exhaust ring", "Intake hub", "Exhaust hub"]
    );
    let s = starts[3];
    assert_eq!(parts[0].1, s..s + 12);
    assert_eq!(parts[3].1, s + 30..s + 34);
    // Every zone: all segments, each within the device.
    let all = d.segments(None);
    assert_eq!(
        all.iter().map(|(_, r)| r.len()).sum::<usize>(),
        d.led_count()
    );
    // No segments on the G815.
    assert!(g815().segments(None).is_empty());
}

#[test]
fn g815_key_groups() {
    let d = g815();
    let groups = key_groups(&d, PhysicalLayout::Ansi);
    let names: Vec<&str> = groups.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(
        names,
        [
            "Main keys",
            "Letters",
            "Number row",
            "Function keys",
            "Modifiers",
            "Navigation",
            "Arrows",
            "Number pad",
            "Media",
            "Macro keys"
        ]
    );
    let size = |name: &str| groups.iter().find(|(n, _)| n == name).unwrap().1.len();
    assert_eq!(size("Letters"), 26);
    assert_eq!(size("Number row"), 13);
    assert_eq!(size("Function keys"), 12);
    assert_eq!(size("Modifiers"), 9); // both Ctrl, Shift, Alt, Windows, and Menu
    assert_eq!(size("Navigation"), 9);
    assert_eq!(size("Arrows"), 4);
    assert_eq!(size("Number pad"), 17);
    assert_eq!(size("Media"), 4);
    assert_eq!(size("Macro keys"), 5);
    // Main keys: the ANSI typing block, without ISO-only keys or Escape and F-keys.
    let main: Vec<&str> = groups[0]
        .1
        .iter()
        .map(|&i| d.controller.leds[i].name.as_str())
        .collect();
    assert_eq!(main.len(), 61);
    assert!(main.contains(&"Key: Space") && main.contains(&"Key: \\ (ANSI)"));
    assert!(!main.contains(&"Key: #") && !main.contains(&"Key: Escape"));
    // ISO swaps the shape-only keys.
    let iso = key_groups(&d, PhysicalLayout::Iso);
    let iso_main: Vec<&str> = iso[0]
        .1
        .iter()
        .map(|&i| d.controller.leds[i].name.as_str())
        .collect();
    assert!(iso_main.contains(&"Key: #") && !iso_main.contains(&"Key: \\ (ANSI)"));
    // Not a keyboard: no groups.
    assert!(key_groups(&hub(), PhysicalLayout::Ansi).is_empty());
}

fn fixture_device(json: &str) -> Device {
    let c: Controller = MockBackend::parse_devices(json).unwrap().remove(0).1;
    Device::new(0, c)
}

#[test]
fn motherboard_zones_are_captioned_wrapped_strips() {
    let d = fixture_device(include_str!(
        "../../../fixtures/asrock-x670e.controllers.json"
    ));
    let l = layout_for(&d, PhysicalLayout::Ansi);
    assert_eq!(l.source, "LED strip");
    assert_eq!(l.keys.len(), d.controller.leds.len());
    // One block per zone, named as OpenRGB names them, so the page can tab through them.
    let captions: Vec<&str> = l.blocks.iter().map(|b| b.caption.as_str()).collect();
    assert_eq!(
        captions,
        [
            "RGB LED 1 Header",
            "Addressable Header 1",
            "Addressable Header 2",
            "PCH",
            "PCB",
            "Addressable Header 3/Audio"
        ]
    );
    // An 80-LED header wraps to rows of 20.
    let header = &l.blocks[1];
    assert_eq!(header.keys.len(), 80);
    assert_eq!(header.w, 20.);
    assert!((header.h - (4. + CAPTION_HEIGHT)).abs() < 1e-4);
    assert!(l.width <= 20.);
}

#[test]
fn single_light_zones_are_one_named_row() {
    let d = fixture_device(include_str!(
        "../../../fixtures/evga-ampere-gpu.controllers.json"
    ));
    let l = layout_for(&d, PhysicalLayout::Ansi);
    assert!(l.blocks.is_empty());
    let labels: Vec<&str> = l.keys.iter().map(|k| k.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "Front Logo",
            "End plate Logo",
            "Back Logo",
            "Addressable Header"
        ]
    );
    assert!(l.keys.iter().all(|k| k.y == 0.));
}
