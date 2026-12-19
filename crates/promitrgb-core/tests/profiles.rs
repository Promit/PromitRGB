use promitrgb_core::device::DeviceRef;
use promitrgb_core::profiles::{NameError, Profile, ProfileEntry, Profiles, file_stem};

fn temp_dir(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("promitrgb-profiles-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn key(name: &str) -> DeviceRef {
    DeviceRef {
        id: format!("hash-{name}"),
        vendor: "Test".into(),
        name: name.into(),
    }
}

/// A profile whose entries are `(device, preset)`; each preset's id is `id-<device>-<preset>`.
fn profile(name: &str, entries: &[(&str, &str)]) -> Profile {
    Profile {
        entries: entries
            .iter()
            .map(|(d, p)| ProfileEntry {
                device: key(d),
                preset_id: format!("id-{d}-{p}"),
                preset: (*p).into(),
            })
            .collect(),
        ..Profile::new(name)
    }
}

fn preset_id<'a>(p: &'a Profile, device: &str) -> Option<&'a str> {
    p.entry_for(&key(device).id).map(|e| e.preset_id.as_str())
}

fn names(ps: &Profiles) -> Vec<String> {
    ps.list().into_iter().map(|(_, n)| n).collect()
}

#[test]
fn each_profile_is_its_own_file_and_loads_back() {
    let dir = temp_dir("files");
    let mut ps = Profiles::load(&dir);
    assert!(ps.is_empty());
    let night = profile("Night / Movie", &[("Keyboard", "Dim")]);
    let gaming = profile("Gaming", &[("Keyboard", "Red"), ("Mouse", "Red")]);
    assert_ne!(night.id, gaming.id);
    ps.add(night).unwrap();
    ps.add(gaming.clone()).unwrap();
    let mut files: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    files.sort();
    assert_eq!(files, ["gaming.json", "night-movie.json"]);
    // Something else in the folder is ignored.
    std::fs::write(dir.join("notes.json"), "{\"hello\": 1}").unwrap();
    let back = Profiles::load(&dir);
    assert_eq!(names(&back), ["Gaming", "Night / Movie"]);
    assert_eq!(back.get(&gaming.id), Some(&gaming));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn names_must_be_free() {
    let dir = temp_dir("names");
    let mut ps = Profiles::load(&dir);
    let gaming = profile("Gaming", &[]);
    ps.add(gaming.clone()).unwrap();
    assert_eq!(ps.check_name("  ", None), Err(NameError::Empty));
    assert_eq!(ps.check_name("gaming", None), Err(NameError::Taken));
    // Would share a file with "Gaming".
    assert_eq!(ps.check_name("Gaming!", None), Err(NameError::Taken));
    // A profile keeps its own name, or changes only its case.
    assert_eq!(ps.check_name("GAMING", Some(&gaming.id)), Ok(()));
    assert_eq!(ps.next_name(), "Profile 1");
    ps.add(profile("Profile 1", &[])).unwrap();
    assert_eq!(ps.next_name(), "Profile 2");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn renaming_moves_the_file_and_keeps_the_id() {
    let dir = temp_dir("rename");
    let mut ps = Profiles::load(&dir);
    let p1 = profile("Profile 1", &[("Keyboard", "Dim")]);
    ps.add(p1.clone()).unwrap();
    ps.add(profile("Work", &[])).unwrap();
    assert!(ps.rename(&p1.id, "Work").is_err());
    ps.rename(&p1.id, "Night").unwrap();
    assert!(!dir.join("profile-1.json").exists());
    assert!(dir.join("night.json").exists());
    let back = Profiles::load(&dir);
    assert_eq!(names(&back), ["Night", "Work"]);
    let night = back.get(&p1.id).unwrap();
    assert_eq!(night.name, "Night");
    assert_eq!(preset_id(night, "Keyboard"), Some("id-Keyboard-Dim"));
    // Only the case changes: same file.
    let mut ps = back;
    ps.rename(&p1.id, "night").unwrap();
    assert_eq!(names(&Profiles::load(&dir)), ["night", "Work"]);
    assert!(dir.join("night.json").exists(), "same file");
    // Renaming to its own name keeps the file too.
    ps.rename(&p1.id, "night").unwrap();
    assert!(dir.join("night.json").exists());
    assert!(!dir.join("night-2.json").exists());
    ps.delete(&p1.id).unwrap();
    assert!(!dir.join("night.json").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn renamed_presets_only_change_labels() {
    let dir = temp_dir("follow");
    let mut ps = Profiles::load(&dir);
    let a = profile("A", &[("Keyboard", "Red"), ("Mouse", "Red")]);
    let b = profile("B", &[("Keyboard", "Blue")]);
    ps.add(a.clone()).unwrap();
    ps.add(b.clone()).unwrap();
    // Only the keyboard's "Red" is renamed; the mouse's "Red" is another preset.
    let changed = ps
        .preset_renamed(&key("Keyboard").id, "id-Keyboard-Red", "Crimson")
        .unwrap();
    assert_eq!(changed, std::slice::from_ref(&a.id));
    let back = Profiles::load(&dir);
    let a2 = back.get(&a.id).unwrap();
    let kb = a2.entry_for(&key("Keyboard").id).unwrap();
    assert_eq!(
        (kb.preset_id.as_str(), kb.preset.as_str()),
        ("id-Keyboard-Red", "Crimson")
    );
    assert_eq!(a2.entry_for(&key("Mouse").id).unwrap().preset, "Red");
    assert_eq!(back.get(&b.id), Some(&b));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn entries_are_set_and_cleared() {
    let mut p = profile("A", &[("Keyboard", "Red")]);
    p.set_preset(&key("Mouse"), Some(("m-blue".into(), "Blue".into())));
    p.set_preset(&key("Keyboard"), Some(("k-green".into(), "Green".into())));
    assert_eq!(preset_id(&p, "Keyboard"), Some("k-green"));
    p.set_preset(&key("Keyboard"), None);
    assert_eq!(preset_id(&p, "Keyboard"), None);
    assert_eq!(p.entries.len(), 1);
}

#[test]
fn file_stems_are_plain() {
    assert_eq!(file_stem("Night / Movie"), "night-movie");
    assert_eq!(file_stem("  Gaming!! "), "gaming");
    assert_eq!(file_stem("***"), "profile");
    assert_eq!(file_stem("Café 2"), "café-2");
}

#[test]
fn missing_or_shared_profile_ids_are_repaired_on_load() {
    let dir = temp_dir("repair");
    let mut ps = Profiles::load(&dir);
    let gaming = profile("Gaming", &[]);
    ps.add(gaming.clone()).unwrap();
    // A copy of gaming.json (same id), and a profile with no id.
    std::fs::copy(dir.join("gaming.json"), dir.join("gaming-copy.json")).unwrap();
    std::fs::write(
        dir.join("old.json"),
        r#"{"format": "promitrgb-profile", "version": 1, "name": "Old", "entries": []}"#,
    )
    .unwrap();
    let back = Profiles::load(&dir);
    let list = back.list();
    assert_eq!(list.len(), 3);
    let ids: std::collections::BTreeSet<&str> = list.iter().map(|(i, _)| i.as_str()).collect();
    assert_eq!(ids.len(), 3, "every profile has its own id");
    assert!(!ids.contains(""));
    // The first file (by name) keeps the id; the repairs are written back.
    assert_eq!(back.get(&gaming.id).unwrap().name, "Gaming");
    assert_eq!(Profiles::load(&dir), back);
    let _ = std::fs::remove_dir_all(&dir);
}
