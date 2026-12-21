use orgb_proto::Color;
use promitrgb_core::device::DeviceRef;
use promitrgb_core::edit::Lighting;
use promitrgb_core::preset_file::{Duplicates, Imported, SourceDevice};
use promitrgb_core::presets::{DeviceLighting, Preset};
use promitrgb_core::profile_bundle::{BundleEntry, NoDevice, ProfileBundle};

const R: Color = Color::rgb(255, 0, 0);
const G: Color = Color::rgb(0, 255, 0);

fn preset(id: &str, name: &str, base: Color) -> Preset {
    Preset {
        id: id.into(),
        name: name.into(),
        mode: None,
        lighting: Lighting {
            base,
            ..Default::default()
        },
        settings: Default::default(),
    }
}

fn dev(id: &str, name: &str) -> DeviceRef {
    DeviceRef {
        id: id.into(),
        vendor: "Test".into(),
        name: name.into(),
    }
}

fn entry(name: &str, device_id: Option<&str>) -> BundleEntry {
    BundleEntry {
        device: SourceDevice {
            vendor: "Test".into(),
            name: name.into(),
            led_count: 10,
        },
        device_id: device_id.map(Into::into),
        preset: preset("p1", "Night", R),
    }
}

#[test]
fn bundles_round_trip_and_hold_no_serials() {
    let b = ProfileBundle::new("prof-1", "Evening", vec![entry("Keyboard", Some("abc"))]);
    let json = serde_json::to_string_pretty(&b).unwrap();
    assert!(!json.contains("serial"));
    assert_eq!(ProfileBundle::parse(&json).unwrap(), b);
    assert!(
        ProfileBundle::parse(
            r#"{"format": "promitrgb-preset", "version": 1, "name": "x", "entries": []}"#
        )
        .is_err()
    );
}

#[test]
fn devices_are_matched_by_hash_then_by_model() {
    let here = [
        dev("a", "Fan hub"),
        dev("b", "Fan hub"),
        dev("c", "Keyboard"),
    ];
    // The one it came from, when it's here.
    assert_eq!(entry("Fan hub", Some("b")).pick(&here).unwrap().id, "b");
    // Elsewhere: the only one of that model.
    assert_eq!(entry("Keyboard", Some("zzz")).pick(&here).unwrap().id, "c");
    // Two of the model and no hash to go by: can't tell.
    assert_eq!(entry("Fan hub", None).pick(&here), Err(NoDevice::Ambiguous));
    assert_eq!(entry("Mouse", None).pick(&here), Err(NoDevice::Missing));
}

#[test]
fn new_presets_keep_their_ids() {
    let mut dl = DeviceLighting::default();
    dl.presets.push(preset("other", "Night", G));
    let (what, id, name) = dl.import_bundled(preset("p1", "Night", R), Duplicates::Preserve);
    assert_eq!(
        (what, id.as_str(), name.as_str()),
        (Imported::Added, "p1", "Night (2)")
    );
}

#[test]
fn overwrite_replaces_the_preset_with_the_same_id() {
    let mut dl = DeviceLighting::default();
    dl.presets.push(preset("p1", "Old name", G));
    dl.active = Some("Old name".into());
    let (what, id, name) = dl.import_bundled(preset("p1", "Night", R), Duplicates::Overwrite);
    assert_eq!(
        (what, id.as_str(), name.as_str()),
        (Imported::Replaced, "p1", "Night")
    );
    assert_eq!(dl.presets.len(), 1);
    assert_eq!(dl.presets[0].lighting.base, R);
    assert_eq!(
        dl.active.as_deref(),
        Some("Night"),
        "the active preset follows"
    );
}

#[test]
fn preserve_reuses_the_same_preset_and_copies_a_different_one() {
    let mut dl = DeviceLighting::default();
    dl.presets.push(preset("p1", "Night", R));
    let (what, id, _) =
        dl.import_bundled(preset("p1", "Renamed elsewhere", R), Duplicates::Preserve);
    assert_eq!((what, id.as_str()), (Imported::Reused, "p1"));
    assert_eq!(dl.presets.len(), 1);
    let (what, id, name) = dl.import_bundled(preset("p1", "Night", G), Duplicates::Preserve);
    assert_eq!(what, Imported::Copied);
    assert_ne!(id, "p1");
    assert_eq!(name, "Night (2)");
    assert_eq!(
        dl.preset("Night").unwrap().lighting.base,
        R,
        "the original is kept"
    );
}
