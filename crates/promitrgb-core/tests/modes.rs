use orgb_proto::Direction;
use promitrgb_core::backend::MockBackend;
use promitrgb_core::modes::{ModeControls, SaveSupport, from_fraction, to_fraction};

const FIXTURE: &str = include_str!("../../../fixtures/g815.controllers.json");

#[test]
fn g815_modes() {
    let c = MockBackend::parse_devices(FIXTURE).unwrap().remove(0).1;
    let names: Vec<&str> = c.modes.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(names, ["Direct", "Static", "Off", "Cycle", "Breathing"]);
    let direct = ModeControls::of(&c.modes[0]);
    assert!(direct.per_led);
    let stat = ModeControls::of(&c.modes[1]);
    assert_eq!(stat.mode_colors, Some((1, 1)));
    assert!(
        ModeControls::of(&c.modes[2]).is_empty(),
        "Off has nothing to adjust"
    );
    let cycle = ModeControls::of(&c.modes[3]);
    assert_eq!(cycle.speed, Some((200, 10)), "slower is bigger on the G815");
    assert!(cycle.brightness.is_none(), "brightness range is 0..0");
    assert!(cycle.directions.is_empty());
    let _ = Direction::Left;
}

#[test]
fn fractions_handle_inverted_ranges() {
    assert_eq!(to_fraction(10, (200, 10)), 1.0);
    assert_eq!(to_fraction(200, (200, 10)), 0.0);
    assert_eq!(from_fraction(1.0, (200, 10)), 10);
    assert_eq!(from_fraction(0.5, (200, 10)), 105);
    assert_eq!(from_fraction(0.5, (0, 100)), 50);
}

#[test]
fn which_modes_can_be_saved_to_the_device() {
    let g815 = MockBackend::parse_devices(FIXTURE).unwrap().remove(0).1;
    assert!(
        g815.modes
            .iter()
            .all(|m| SaveSupport::of(m) == SaveSupport::None)
    );
    let evga = MockBackend::parse_devices(include_str!(
        "../../../fixtures/evga-ampere-gpu.controllers.json"
    ))
    .unwrap()
    .remove(0)
    .1;
    assert!(
        evga.modes
            .iter()
            .all(|m| SaveSupport::of(m) == SaveSupport::Manual)
    );
}
