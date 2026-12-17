use orgb_proto::Color;
use promitrgb_core::edit::{DeviceEditor, History, Lighting, Selection, colors_in_use};
use promitrgb_core::palette::{Palette, RECENT_LIMIT};

const R: Color = Color { r: 255, g: 0, b: 0 };
const G: Color = Color { r: 0, g: 255, b: 0 };
const B: Color = Color { r: 0, g: 0, b: 255 };
const K: Color = Color::BLACK;

#[test]
fn lighting_round_trips_colours() {
    let colors = vec![R, R, G, R, B, R];
    let l = Lighting::from_colors(&colors);
    assert_eq!(l.base, R);
    assert_eq!(l.individual.len(), 2);
    assert_eq!(l.flatten(6), colors);
    // All black stays a black base with nothing individual.
    let l = Lighting::from_colors(&[K; 4]);
    assert_eq!((l.base, l.individual.len()), (K, 0));
}

#[test]
fn individual_colours_sit_on_top_of_base() {
    let mut l = Lighting {
        base: K,
        ..Default::default()
    };
    l.set_leds([1, 2], R);
    assert_eq!(l.flatten(4), vec![K, R, R, K]);
    l.base = B;
    assert_eq!(l.flatten(4), vec![B, R, R, B]);
    l.clear_leds([1]);
    assert_eq!(l.flatten(4), vec![B, B, R, B]);
}

#[test]
fn replace_everywhere_hits_base_and_keys() {
    let mut l = Lighting::from_colors(&[R, R, G, R]);
    l.set_leds([3], G);
    l.replace_everywhere(R, B);
    assert_eq!(l.flatten(4), vec![B, B, G, G]);
    l.replace_everywhere(G, B);
    assert_eq!(l.flatten(4), vec![B; 4]);
    assert!(l.individual.is_empty(), "simplified");
}

#[test]
fn colours_in_use_most_used_first() {
    assert_eq!(
        colors_in_use(&[G, R, R, B, R, G]),
        vec![(R, 3), (G, 2), (B, 1)]
    );
}

#[test]
fn selection_ops() {
    let mut s = Selection::default();
    s.select_only(3);
    s.toggle(4);
    s.toggle(3);
    assert_eq!(s.iter().collect::<Vec<_>>(), vec![4]);
    s.select_color(&[R, G, R, R], R, false);
    assert_eq!(s.iter().collect::<Vec<_>>(), vec![0, 2, 3]);
    s.select_color(&[R, G, R, R], G, true);
    assert_eq!(s.len(), 4);
}

#[test]
fn editor_paints_selection_or_base_with_undo() {
    let mut e = DeviceEditor::new(&[K; 4]);
    assert!(e.paint(B, false)); // nothing selected: base
    assert_eq!(e.colors(), vec![B; 4]);
    e.selection.select_only(2);
    assert!(e.paint(R, false));
    assert_eq!(e.colors(), vec![B, B, R, B]);
    assert_eq!(e.target_color(), R);
    assert!(!e.paint(R, false), "no-op isn't an undo step");
    assert!(e.undo());
    assert_eq!(e.colors(), vec![B; 4]);
    assert!(e.undo());
    assert_eq!(e.colors(), vec![K; 4]);
    assert!(!e.undo());
    assert!(e.redo() && e.redo());
    assert_eq!(e.colors(), vec![B, B, R, B]);
}

#[test]
fn a_drag_is_one_undo_step() {
    let mut e = DeviceEditor::new(&[K; 2]);
    e.selection.select_only(0);
    e.paint(Color::rgb(10, 0, 0), false);
    for v in 11..60 {
        e.paint(Color::rgb(v, 0, 0), true);
    }
    assert_eq!(e.colors()[0], Color::rgb(59, 0, 0));
    e.undo();
    assert_eq!(e.colors(), vec![K; 2]);
}

#[test]
fn history_limit() {
    let mut h = History::new(3);
    for i in 0..10 {
        h.record(i);
    }
    let mut cur = 10;
    let mut steps = 0;
    while let Some(prev) = h.undo(cur) {
        cur = prev;
        steps += 1;
    }
    assert_eq!((steps, cur), (3, 7));
}

#[test]
fn palette_saved_and_recent() {
    let mut p = Palette::default();
    assert!(p.save(R));
    assert!(!p.save(R));
    p.unsave(R);
    assert!(p.saved.is_empty());
    for v in 0..20u8 {
        p.used(Color::rgb(v, 0, 0));
    }
    p.used(Color::rgb(5, 0, 0));
    assert_eq!(p.recent.len(), RECENT_LIMIT);
    assert_eq!(p.recent[0], Color::rgb(5, 0, 0));
    assert_eq!(
        p.recent
            .iter()
            .filter(|c| **c == Color::rgb(5, 0, 0))
            .count(),
        1
    );
}

#[test]
fn device_file_round_trip() {
    use promitrgb_core::device::DeviceKey;
    use promitrgb_core::palette::DeviceFile;
    let dir = std::env::temp_dir().join(format!("promitrgb-test-{}", std::process::id()));
    let key = DeviceKey {
        vendor: "V".into(),
        name: "N".into(),
        serial: "S".into(),
        location: None,
    };
    let mut f = DeviceFile::load(&dir, &key);
    f.palette.save(G);
    f.save(&dir, &key).unwrap();
    assert_eq!(DeviceFile::load(&dir, &key).palette.saved, vec![G]);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn groups_stack_between_base_and_individual() {
    use promitrgb_core::edit::Source;
    let mut l = Lighting {
        base: K,
        ..Default::default()
    };
    let a = l.add_group("A", [0, 1, 2], R);
    let b = l.add_group("B", [2, 3], G);
    l.set_leds([1], B);
    assert_eq!(l.flatten(5), vec![R, B, G, G, K]);
    assert_eq!(l.source_of(2), Source::Group(b));
    assert_eq!(l.source_of(1), Source::Individual);
    assert_eq!(l.source_of(4), Source::Base);
    // Reorder: A on top now wins the overlap.
    l.move_group(a, 1);
    assert_eq!(l.flatten(5), vec![R, B, R, G, K]);
    // Hidden groups don't count.
    l.group_mut(a).unwrap().visible = false;
    assert_eq!(l.flatten(5), vec![K, B, G, G, K]);
    l.remove_group(b);
    assert_eq!(l.flatten(5), vec![K, B, K, K, K]);
    assert_eq!(l.next_group_name(), "Group 1");
}

#[test]
fn individual_colours_equal_to_their_group_are_dropped() {
    let mut l = Lighting {
        base: K,
        ..Default::default()
    };
    l.add_group("A", [0, 1], R);
    l.set_leds([0], R);
    l.set_leds([1], G);
    l.simplify();
    assert_eq!(l.individual.len(), 1);
    assert_eq!(l.flatten(2), vec![R, G]);
}

#[test]
fn editor_groups_from_selection_and_paints_them() {
    let mut e = DeviceEditor::new(&[K; 4]);
    e.selection.set([1, 2]);
    e.paint(B, false);
    let id = e.group_from_selection(R).unwrap();
    assert_eq!(e.colors(), vec![K, R, R, K]);
    assert!(e.lighting.individual.is_empty(), "keys now show the group");
    assert_eq!(e.target_color(), R);
    e.paint(G, false);
    assert_eq!(e.lighting.group(id).unwrap().color, G);
    assert_eq!(e.colors(), vec![K, G, G, K]);
    e.undo();
    e.undo();
    assert!(e.active_group.is_none(), "group undone");
    assert_eq!(e.colors(), vec![K, B, B, K]);
}

#[test]
fn replace_everywhere_includes_groups() {
    let mut l = Lighting {
        base: K,
        ..Default::default()
    };
    l.add_group("A", [0], R);
    l.replace_everywhere(R, G);
    assert_eq!(l.flatten(2), vec![G, K]);
}
