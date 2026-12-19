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

const SHAPES: &str = include_str!("../../../fixtures/zone-shapes.controllers.json");

fn shapes(name: &str) -> Device {
    let (id, c) = MockBackend::parse_devices(SHAPES)
        .unwrap()
        .into_iter()
        .find(|(_, c)| c.name == name)
        .unwrap();
    Device::new(id, c)
}

fn block<'a>(
    l: &'a promitrgb_core::layout::DeviceLayout,
    caption: &str,
) -> &'a promitrgb_core::layout::Block {
    l.blocks.iter().find(|b| b.caption == caption).unwrap()
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-4
}

#[test]
fn every_strip_shape_gets_a_block() {
    let d = shapes("PromitRGB Test Strip Controller");
    let l = layout_for(&d, PhysicalLayout::Ansi);
    assert_eq!(l.source, "LED strip");
    assert_eq!(l.keys.len(), d.controller.leds.len());
    // The fixed empty port has nothing to show; the empty resizable channel stays.
    let captions: Vec<&str> = l.blocks.iter().map(|b| b.caption.as_str()).collect();
    assert_eq!(
        captions,
        [
            "Status light",
            "Short strip",
            "Long strip",
            "Fan ring",
            "Segmented bar",
            "Channel 1",
            "Channel 2"
        ]
    );
    // Blocks know their zone, which differs from the block index after a skipped zone.
    assert_eq!(block(&l, "Channel 2").zone, 6);
    assert!(block(&l, "Channel 2").keys.is_empty());
    // 45 LEDs wrap to 20 + 20 + 5.
    let long = block(&l, "Long strip");
    assert_eq!(long.w, 20.);
    assert!(close(long.h, 3. + CAPTION_HEIGHT));
    let short = block(&l, "Short strip");
    assert_eq!(short.w, 8.);
    assert!(close(short.h, 1. + CAPTION_HEIGHT));
    // Showing one block at a time keeps it within the wrap width.
    for i in 0..l.blocks.len() {
        assert!(l.block_only(i).width <= 20.);
    }
}

#[test]
fn ring_and_segmented_zones_list_their_parts() {
    let d = shapes("PromitRGB Test Strip Controller");
    let zone = |name: &str| d.controller.zones.iter().position(|z| z.name == name);
    let starts = d.controller.zone_start_indices();
    let ring = zone("Fan ring").unwrap();
    assert_eq!(
        d.segments(Some(ring)),
        vec![
            ("Top half".to_string(), starts[ring]..starts[ring] + 8),
            (
                "Bottom half".to_string(),
                starts[ring] + 8..starts[ring] + 16
            ),
        ]
    );
    let bar = zone("Segmented bar").unwrap();
    let names: Vec<String> = d.segments(Some(bar)).into_iter().map(|s| s.0).collect();
    assert_eq!(names, ["Left", "Middle", "Right"]);
}

#[test]
fn resizable_zones_are_marked() {
    let d = shapes("PromitRGB Test Strip Controller");
    let resizable: Vec<&str> = (0..d.controller.zones.len())
        .filter(|&z| d.controller.zone_resizable(z))
        .map(|z| d.controller.zones[z].name.as_str())
        .collect();
    assert_eq!(resizable, ["Channel 1", "Channel 2"]);
    // Growing the empty channel adds LEDs at its place in the list.
    let mut c = d.controller.clone();
    let before = c.leds.len();
    assert!(c.resize_zone(6, 5));
    assert_eq!(c.leds.len(), before + 5);
    assert_eq!(c.colors.len(), c.leds.len());
    let start = c.zone_start_indices()[6];
    assert_eq!(c.leds[start].name, "Channel 2, LED 1");
    // Out of range or fixed: nothing happens.
    assert!(!c.resize_zone(6, 61));
    assert!(!c.resize_zone(1, 3));
}

#[test]
fn a_matrix_device_wraps_its_other_zones() {
    let d = shapes("PromitRGB Test Panel");
    let l = layout_for(&d, PhysicalLayout::Ansi);
    assert_eq!(l.source, "matrix map");
    assert_eq!(l.keys.len(), d.controller.leds.len());
    let panel = block(&l, "Panel");
    assert_eq!(panel.keys.len(), 22);
    assert_eq!((panel.w, panel.h - CAPTION_HEIGHT), (6., 4.));
    let edge = block(&l, "Edge strip");
    assert_eq!(edge.w, 20.);
    assert!(close(edge.h, 2. + CAPTION_HEIGHT));
}

#[test]
fn generic_led_names_are_shortened_to_their_number() {
    use promitrgb_core::layout::short_label;
    assert_eq!(short_label("LED 12"), "12");
    assert_eq!(short_label("Panel, LED 3"), "3");
    assert_eq!(short_label("Addressable Header 1, LED 40"), "40");
    assert_eq!(short_label("Underglow LED 7"), "7");
    // Anything else is left alone.
    assert_eq!(short_label("Logo"), "Logo");
    assert_eq!(short_label("Panel, LED strip"), "Panel, LED strip");
    let l = layout_for(&shapes("PromitRGB Test Panel"), PhysicalLayout::Ansi);
    assert_eq!(l.keys[0].label, "1");
}

#[test]
fn a_keyboard_with_an_underglow_gets_a_tab_for_each() {
    let d = shapes("PromitRGB Test Keyboard with Underglow");
    let l = layout_for(&d, PhysicalLayout::Ansi);
    assert_eq!(l.source, "standard keyboard");
    assert_eq!(l.block_names(), vec!["Keyboard", "Underglow"]);
    // The keyboard block is only the keyboard: a real full-size board, its empty grid
    // spots and ISO keys hidden, nothing of the underglow strung out under it.
    let kb = l.block_only(0);
    assert!(
        kb.width < 23. && kb.height < 8.,
        "{} x {}",
        kb.width,
        kb.height
    );
    let names = |keys: &[promitrgb_core::layout::KeyRect]| -> Vec<String> {
        keys.iter()
            .map(|k| d.controller.leds[k.led].name.clone())
            .collect()
    };
    let kb_names = names(&kb.keys);
    assert!(kb_names.iter().all(|n| n.starts_with("Key: ")));
    assert!(kb_names.contains(&"Key: Media Mute".to_string()));
    let enter = key(&l, &d, "Key: Enter");
    assert_eq!(enter.w, 2.25);
    assert!(
        l.hidden
            .iter()
            .any(|&i| d.controller.leds[i].name.is_empty())
    );
    assert!(
        l.hidden
            .iter()
            .any(|&i| d.controller.leds[i].name == "Key: \\ (ISO)")
    );
    // The underglow is its own 22 x 3 grid, labelled by number.
    let glow = l.block_only(1);
    assert_eq!(glow.keys.len(), 66);
    assert_eq!((glow.width, glow.height), (22., 3.));
    assert!(
        names(&glow.keys)
            .iter()
            .all(|n| n.starts_with("Underglow LED "))
    );
    assert_eq!(glow.keys[6].label, "7");
    // Every LED is drawn once or hidden.
    let mut seen: Vec<usize> = l
        .keys
        .iter()
        .map(|k| k.led)
        .chain(l.hidden.iter().copied())
        .collect();
    seen.sort();
    assert_eq!(seen, (0..d.led_count()).collect::<Vec<_>>());
    // Its key groups are still the keyboard's.
    assert!(
        key_groups(&d, PhysicalLayout::Ansi)
            .iter()
            .any(|(g, _)| g == "Letters")
    );
}

#[test]
fn a_keyboards_other_zones_join_it_only_by_name() {
    use orgb_proto::{Led, Zone, ZoneType};
    let mut d = shapes("PromitRGB Test Keyboard with Underglow");
    let c = &mut d.controller;
    let base = c.zones[1].clone();
    let small = |name: &str, count: u32| Zone {
        name: name.to_string(),
        kind: ZoneType::Linear,
        leds_min: count,
        leds_max: count,
        leds_count: count,
        matrix_map: None,
        ..base.clone()
    };
    // A logo zone sits on the board; a small zone of generic lights gets a tab like
    // any other zone, however few LEDs it has.
    c.zones.push(small("Logo", 1));
    c.leds.push(Led {
        name: "Logo".into(),
    });
    c.zones.push(small("Indicators", 3));
    for i in 1..=3 {
        c.leds.push(Led {
            name: format!("Indicators LED {i}"),
        });
    }
    c.colors.resize(c.leds.len(), Default::default());
    let l = layout_for(&d, PhysicalLayout::Ansi);
    assert_eq!(l.block_names(), vec!["Keyboard", "Underglow", "Indicators"]);
    let kb = l.block_only(0);
    assert!(
        kb.keys
            .iter()
            .any(|k| d.controller.leds[k.led].name == "Logo")
    );
}
