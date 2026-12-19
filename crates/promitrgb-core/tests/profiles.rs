use promitrgb_core::device::DeviceKey;
use promitrgb_core::profiles::{NameError, Profile, ProfileEntry, Profiles, file_stem};

fn temp_dir(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("promitrgb-profiles-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn key(name: &str) -> DeviceKey {
    DeviceKey {
        vendor: "Test".into(),
        name: name.into(),
        serial: "1".into(),
        location: None,
    }
}

fn profile(name: &str, entries: &[(&str, &str)]) -> Profile {
    Profile {
        name: name.into(),
        entries: entries
            .iter()
            .map(|(d, p)| ProfileEntry {
                device: key(d),
                preset: (*p).into(),
            })
            .collect(),
    }
}

#[test]
fn each_profile_is_its_own_file_and_loads_back() {
    let dir = temp_dir("files");
    let mut ps = Profiles::load(&dir);
    assert!(ps.is_empty());
    ps.add(profile("Night / Movie", &[("Keyboard", "Dim")]))
        .unwrap();
    ps.add(profile("Gaming", &[("Keyboard", "Red"), ("Mouse", "Red")]))
        .unwrap();
    let mut files: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    files.sort();
    assert_eq!(files, ["gaming.json", "night-movie.json"]);
    // Something else in the folder is ignored.
    std::fs::write(dir.join("notes.json"), "{\"hello\": 1}").unwrap();
    let back = Profiles::load(&dir);
    assert_eq!(back.names(), ["Gaming", "Night / Movie"]);
    assert_eq!(back.get("Gaming"), ps.get("Gaming"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn names_must_be_free() {
    let dir = temp_dir("names");
    let mut ps = Profiles::load(&dir);
    ps.add(profile("Gaming", &[])).unwrap();
    assert_eq!(ps.check_name("  ", None), Err(NameError::Empty));
    assert_eq!(ps.check_name("gaming", None), Err(NameError::Taken));
    // Would share a file with "Gaming".
    assert_eq!(ps.check_name("Gaming!", None), Err(NameError::Taken));
    // A profile keeps its own name, or changes only its case.
    assert_eq!(ps.check_name("GAMING", Some("Gaming")), Ok(()));
    assert_eq!(ps.next_name(), "Profile 1");
    ps.add(profile("Profile 1", &[])).unwrap();
    assert_eq!(ps.next_name(), "Profile 2");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn renaming_moves_the_file() {
    let dir = temp_dir("rename");
    let mut ps = Profiles::load(&dir);
    ps.add(profile("Profile 1", &[("Keyboard", "Dim")]))
        .unwrap();
    ps.add(profile("Work", &[])).unwrap();
    assert!(ps.rename("Profile 1", "Work").is_err());
    ps.rename("Profile 1", "Night").unwrap();
    assert!(!dir.join("profile-1.json").exists());
    assert!(dir.join("night.json").exists());
    let back = Profiles::load(&dir);
    assert_eq!(back.names(), ["Night", "Work"]);
    assert_eq!(
        back.get("Night").unwrap().preset_for(&key("Keyboard")),
        Some("Dim")
    );
    // Only the case changes: same file.
    let mut ps = back;
    ps.rename("Night", "night").unwrap();
    assert_eq!(Profiles::load(&dir).names(), ["night", "Work"]);
    ps.delete("night").unwrap();
    assert!(!dir.join("night.json").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn renamed_presets_are_followed() {
    let dir = temp_dir("follow");
    let mut ps = Profiles::load(&dir);
    ps.add(profile("A", &[("Keyboard", "Red"), ("Mouse", "Red")]))
        .unwrap();
    ps.add(profile("B", &[("Keyboard", "Blue")])).unwrap();
    // Only the keyboard's "Red" is renamed; the mouse's "Red" is another preset.
    let changed = ps
        .preset_renamed(&key("Keyboard"), "Red", "Crimson")
        .unwrap();
    assert_eq!(changed, ["A"]);
    let back = Profiles::load(&dir);
    let a = back.get("A").unwrap();
    assert_eq!(a.preset_for(&key("Keyboard")), Some("Crimson"));
    assert_eq!(a.preset_for(&key("Mouse")), Some("Red"));
    assert_eq!(
        back.get("B").unwrap().preset_for(&key("Keyboard")),
        Some("Blue")
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn entries_are_set_and_cleared() {
    let mut p = profile("A", &[("Keyboard", "Red")]);
    p.set_preset(&key("Mouse"), Some("Blue".into()));
    p.set_preset(&key("Keyboard"), Some("Green".into()));
    assert_eq!(p.preset_for(&key("Keyboard")), Some("Green"));
    p.set_preset(&key("Keyboard"), None);
    assert_eq!(p.preset_for(&key("Keyboard")), None);
    assert_eq!(p.entries.len(), 1);
}

#[test]
fn file_stems_are_plain() {
    assert_eq!(file_stem("Night / Movie"), "night-movie");
    assert_eq!(file_stem("  Gaming!! "), "gaming");
    assert_eq!(file_stem("***"), "profile");
    assert_eq!(file_stem("Café 2"), "café-2");
}
