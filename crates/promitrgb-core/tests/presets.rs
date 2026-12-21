use orgb_proto::Color;
use promitrgb_core::backend::MockBackend;
use promitrgb_core::edit::Lighting;
use promitrgb_core::palette::DeviceFile;
use promitrgb_core::presets::{DeviceLighting, ModeSnapshot, Preset};

const K: Color = Color::rgb(0, 0, 0);
const R: Color = Color::rgb(255, 0, 0);
const G: Color = Color::rgb(0, 255, 0);
const FIXTURE: &str = include_str!("../../../fixtures/g815.controllers.json");

fn preset(l: Lighting) -> Preset {
    Preset {
        id: String::new(),
        name: String::new(),
        mode: None,
        lighting: l,
        settings: Default::default(),
    }
}

#[test]
fn group_membership_is_shared_by_presets() {
    let mut dl = DeviceLighting::default();
    let mut l = Lighting {
        base: K,
        ..Default::default()
    };
    let a = l.add_group("Arrows", [1, 2], R);
    dl.update_groups(&l);
    dl.save_preset("Red", preset(l.clone()));
    l.group_mut(a).unwrap().color = G;
    dl.save_preset("Green", preset(l.clone()));

    // Later, the group gains a key and a new group appears.
    l.group_mut(a).unwrap().leds.insert(3);
    let b = l.add_group("WASD", [5], G);
    dl.update_groups(&l);

    let red = dl.lighting_for(dl.preset("Red").unwrap());
    assert_eq!(
        red.flatten(6),
        vec![K, R, R, R, K, K],
        "Red gets the new key, keeps its colour"
    );
    let new = red.group(b).unwrap();
    assert!(
        !new.visible,
        "a group made later shows up hidden in older presets"
    );

    // Deleting a group from the device removes it everywhere.
    l.remove_group(a);
    dl.update_groups(&l);
    assert!(
        dl.lighting_for(dl.preset("Green").unwrap())
            .group(a)
            .is_none()
    );
}

#[test]
fn save_rename_delete_and_modified() {
    let mut dl = DeviceLighting::default();
    assert_eq!(dl.next_preset_name(), "Preset 1");
    let l = Lighting {
        base: R,
        ..Default::default()
    };
    dl.current = Some(preset(l.clone()));
    dl.save_preset("Preset 1", preset(l.clone()));
    assert_eq!(dl.active.as_deref(), Some("Preset 1"));
    assert!(!dl.is_modified());
    dl.current = Some(preset(Lighting {
        base: G,
        ..Default::default()
    }));
    assert!(dl.is_modified());
    assert!(dl.rename_preset("Preset 1", "Work"));
    assert_eq!(dl.active.as_deref(), Some("Work"));
    dl.save_preset("Games", preset(l));
    assert!(!dl.rename_preset("Work", "Games"), "names are unique");
    assert!(!dl.rename_preset("Work", "  "), "names can't be blank");
    dl.delete_preset("Games");
    assert!(dl.active.is_none());
    assert!(!dl.is_modified(), "nothing to compare with");
    assert_eq!(dl.presets.len(), 1);
}

#[test]
fn mode_snapshots_resolve_by_name_within_range() {
    let c = MockBackend::parse_devices(FIXTURE).unwrap().remove(0).1;
    let mut snap = ModeSnapshot::of(&c.modes[3]);
    snap.speed = 5000;
    let (idx, m) = snap.resolve(&c.modes).unwrap();
    assert_eq!(idx, 3);
    assert_eq!(m.name, "Cycle");
    assert_eq!(m.speed, 200, "clamped into 10..=200");
    let mut stat = ModeSnapshot::of(&c.modes[1]);
    stat.colors = vec![G];
    assert_eq!(stat.resolve(&c.modes).unwrap().1.colors, vec![G]);
    stat.name = "static".into();
    assert_eq!(
        stat.resolve(&c.modes).unwrap().0,
        1,
        "matches ignoring case when exact name differs"
    );
    stat.name = "Rainbow wave".into();
    assert!(
        stat.resolve(&c.modes).is_none(),
        "unknown modes don't apply"
    );
}

#[test]
fn device_files_round_trip() {
    let dir = std::env::temp_dir().join(format!("promitrgb-presets-{}", std::process::id()));
    let c = MockBackend::parse_devices(FIXTURE).unwrap().remove(0).1;
    let key = promitrgb_core::device::DeviceKey::from_controller(&c);
    let mut f = DeviceFile::load(&dir, &key);
    let mut l = Lighting {
        base: K,
        ..Default::default()
    };
    l.add_group("A", [0], R);
    f.lighting.update_groups(&l);
    f.lighting.save_preset("One", preset(l));
    f.save(&dir, &key).unwrap();
    assert_eq!(DeviceFile::load(&dir, &key), f);
    // A file that can't be read is moved aside, not written over.
    let path = DeviceFile::path(&dir, &key);
    std::fs::write(&path, r#"{"lighting": {"presets": "not a list"}}"#).unwrap();
    assert!(DeviceFile::load(&dir, &key).lighting.presets.is_empty());
    assert!(!path.exists());
    assert!(path.with_extension("unreadable").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn presets_get_ids_that_survive_saves_and_renames() {
    let mut dl = DeviceLighting::default();
    let l = Lighting {
        base: R,
        ..Default::default()
    };
    dl.save_preset("Work", preset(l.clone()));
    dl.save_preset("Games", preset(l.clone()));
    let id = dl.preset("Work").unwrap().id.clone();
    assert!(!id.is_empty(), "saving gives an id");
    assert_ne!(dl.preset("Games").unwrap().id, id);
    // Saving over it, or renaming it, keeps the id.
    dl.save_preset(
        "Work",
        preset(Lighting {
            base: G,
            ..l.clone()
        }),
    );
    assert!(dl.rename_preset("Work", "Office"));
    assert_eq!(dl.preset_by_id(&id).unwrap().name, "Office");
    // An import is a preset of its own, whatever id it was exported with.
    let mut copy = dl.preset("Office").unwrap().clone();
    copy.name = "Office".into();
    let name = dl.import_preset(copy);
    assert_eq!(name, "Office (2)");
    let imported = dl.preset(&name).unwrap().id.clone();
    assert_ne!(imported, id);
}

#[test]
fn missing_or_shared_preset_ids_are_repaired_on_load() {
    let dir = std::env::temp_dir().join(format!("promitrgb-ids-{}", std::process::id()));
    let c = MockBackend::parse_devices(FIXTURE).unwrap().remove(0).1;
    let key = promitrgb_core::device::DeviceKey::from_controller(&c);
    let path = DeviceFile::path(&dir, &key);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let lighting = r#"{"base": [255, 0, 0]}"#;
    std::fs::write(
        &path,
        format!(
            r#"{{"device": {{"vendor": "Logitech", "name": "G815", "serial": "1234"}},
                "lighting": {{"presets": [
                {{"name": "A", "lighting": {lighting}}},
                {{"id": "same", "name": "B", "lighting": {lighting}}},
                {{"id": "same", "name": "C", "lighting": {lighting}}}
            ]}}}}"#
        ),
    )
    .unwrap();
    let f = DeviceFile::load(&dir, &key);
    let ids: Vec<&str> = f.lighting.presets.iter().map(|p| p.id.as_str()).collect();
    assert!(!ids[0].is_empty());
    assert_eq!(ids[1], "same", "the first of two keeps its id");
    assert_ne!(ids[2], "same");
    assert_ne!(ids[0], ids[2]);
    // Written back: loading again changes nothing.
    assert_eq!(DeviceFile::load(&dir, &key), f);
    // The device is named by its hash, never its serial; an old entry with the serial is
    // replaced.
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains(&key.id()));
    assert!(!text.contains("serial"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn settings_changes_mark_preset_modified_and_round_trip() {
    use promitrgb_core::device_settings::SettingValue;
    let mut dl = DeviceLighting::default();
    let mut p = preset(Lighting::default());
    p.settings.insert("dpi".into(), SettingValue::Integer(800));
    p.settings
        .insert("control".into(), SettingValue::Text("Software".into()));
    dl.save_preset("Low DPI", p.clone());
    dl.current = Some(p.clone());
    assert!(!dl.is_modified());

    let mut changed = p.clone();
    changed
        .settings
        .insert("dpi".into(), SettingValue::Integer(1600));
    dl.current = Some(changed);
    assert!(dl.is_modified());

    // Round-trips through JSON and preserves empty settings omission.
    let json = serde_json::to_string(&p).unwrap();
    assert!(json.contains(r#""dpi":800"#));
    assert!(json.contains(r#""control":"Software""#));
    assert_eq!(serde_json::from_str::<Preset>(&json).unwrap(), p);

    let empty = preset(Lighting::default());
    let empty_json = serde_json::to_string(&empty).unwrap();
    assert!(!empty_json.contains("settings"));
    assert_eq!(serde_json::from_str::<Preset>(&empty_json).unwrap(), empty);
}
