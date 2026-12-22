//! The game list, which game counts, and putting lighting back afterwards.

use std::path::{Path, PathBuf};

use promitrgb_core::Color;
use promitrgb_core::device::DeviceRef;
use promitrgb_core::edit::Lighting;
use promitrgb_core::games::{GameMatch, GameSession, Games, On, Running, Shown};
use promitrgb_core::presets::Preset;
use promitrgb_core::profiles::Profile;

fn temp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("promitrgb-games-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn device(id: &str) -> DeviceRef {
    DeviceRef {
        id: id.into(),
        vendor: "V".into(),
        name: id.into(),
    }
}

/// A device showing one colour.
fn shown(level: u8) -> Shown {
    Shown {
        preset_id: None,
        state: Preset {
            id: String::new(),
            name: String::new(),
            mode: None,
            lighting: Lighting::from_colors(&[Color {
                r: level,
                g: 0,
                b: 0,
            }]),
            settings: Default::default(),
        },
    }
}

fn profile(devices: &[&str]) -> Profile {
    let mut p = Profile::new("P");
    for d in devices {
        p.set_preset(&device(d), Some(("preset".into(), "Preset".into())));
    }
    p
}

fn on(game: &str, profile: &Profile) -> On {
    On {
        game_id: game.into(),
        profile_id: profile.id.clone(),
    }
}

#[test]
fn programs_match_by_name_and_by_folder_when_asked() {
    let mut m = GameMatch::exe(Path::new("/games/one/Game.exe")).unwrap();
    assert!(m.matches(Path::new("/elsewhere/game.EXE")));
    assert!(!m.matches(Path::new("/games/one/other.exe")));
    let GameMatch::Exe { only_folder, .. } = &mut m;
    *only_folder = true;
    assert!(!m.matches(Path::new("/elsewhere/game.exe")));
    assert!(m.matches(Path::new("/Games/One/game.exe")));
}

#[test]
fn the_list_is_saved_and_its_ids_repaired() {
    let dir = temp("list");
    let mut g = Games::default();
    assert!(g.add("One", Path::new("/a/one.exe")));
    assert!(!g.add("Again", Path::new("/b/ONE.exe")), "already listed");
    assert!(g.add("Two", Path::new("/a/two.exe")));
    g.save(&dir).unwrap();
    assert_eq!(Games::load(&dir), g);

    g.games[1].id = g.games[0].id.clone();
    g.save(&dir).unwrap();
    let loaded = Games::load(&dir);
    assert_eq!(loaded.games[0].id, g.games[0].id);
    assert_ne!(loaded.games[1].id, loaded.games[0].id);
    assert_eq!(Games::load(&dir), loaded, "the repair was written");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_last_started_game_with_a_profile_counts() {
    let mut g = Games::default();
    for n in ["one", "two", "none"] {
        g.add(n, Path::new(&format!("/a/{n}.exe")));
    }
    g.games[0].profile_id = Some("p1".into());
    g.games[1].profile_id = Some("p2".into());
    let id = |g: &Games, r: &Running| g.current(r, |p| p != "gone").map(|o| o.profile_id);

    let mut r = Running::default();
    assert_eq!(id(&g, &r), None);
    r.started(1, "/a/one.exe".into());
    r.started(2, "/a/two.exe".into());
    r.started(3, "/a/none.exe".into());
    assert_eq!(id(&g, &r).as_deref(), Some("p2"), "no profile: passed over");
    // Two processes of one game: it runs until both end.
    r.started(4, "/a/two.exe".into());
    r.ended(2);
    assert!(r.is_running(&g.games[1]));
    r.ended(4);
    assert_eq!(id(&g, &r).as_deref(), Some("p1"), "back to the other game");

    g.games[0].profile_id = Some("gone".into());
    assert_eq!(id(&g, &r), None, "its profile was deleted");
    g.games[0].profile_id = Some("p1".into());
    g.games[0].enabled = false;
    assert_eq!(id(&g, &r), None);
    assert_eq!(g.watched_names(), ["two.exe", "none.exe"]);
}

#[test]
fn a_scan_keeps_the_order_of_known_programs() {
    let mut r = Running::default();
    r.started(5, "/a/b.exe".into());
    r.started(3, "/a/a.exe".into());
    r.started(9, "/a/gone.exe".into());
    r.scanned(vec![
        (3, "/a/a.exe".into()),
        (5, "/a/b.exe".into()),
        (7, "/a/c.exe".into()),
    ]);
    let mut same = Running::default();
    same.started(5, "/a/b.exe".into());
    same.started(3, "/a/a.exe".into());
    same.started(7, "/a/c.exe".into());
    assert_eq!(r, same);
}

#[test]
fn lighting_is_put_back_unless_the_user_changed_it() {
    let p = profile(&["left", "changed", "applied"]);
    let mut s = GameSession::default();
    assert!(!s.wants("left"));
    assert!(s.switch(Some((on("g", &p), &p)), |_| None).is_empty());
    for d in ["left", "changed", "applied"] {
        assert!(s.wants(d));
        s.applied(device(d), shown(1), shown(2));
        assert!(!s.wants(d), "applied once only");
    }
    s.take_over("applied");
    assert!(
        !s.wants("applied"),
        "and not applied over the user's choice"
    );
    // The same game again changes nothing.
    assert!(
        s.switch(Some((on("g", &p), &p)), |_| Some(shown(2)))
            .is_empty()
    );

    let back = s.switch(None, |d| Some(shown(if d.id == "changed" { 7 } else { 2 })));
    assert_eq!(back.len(), 1);
    assert_eq!(back[0].device, device("left"));
    assert_eq!(back[0].before, shown(1));
    assert_eq!(s, GameSession::default());
}

#[test]
fn a_second_game_keeps_what_was_there_before_the_first() {
    let (a, b) = (profile(&["both", "first"]), profile(&["both"]));
    let mut s = GameSession::default();
    s.switch(Some((on("a", &a), &a)), |_| None);
    s.applied(device("both"), shown(1), shown(2));
    s.applied(device("first"), shown(1), shown(2));

    let back = s.switch(Some((on("b", &b), &b)), |_| Some(shown(2)));
    assert_eq!(back.len(), 1, "only the first game's own device");
    assert_eq!(back[0].device, device("first"));
    assert!(s.wants("both"));
    s.applied(device("both"), shown(2), shown(3));

    let back = s.switch(None, |_| Some(shown(3)));
    assert_eq!(back[0].before, shown(1), "not the first game's lighting");
}

#[test]
fn a_session_survives_a_restart_and_waits_for_its_devices() {
    let dir = temp("session");
    let p = profile(&["d"]);
    let mut s = GameSession::default();
    s.switch(Some((on("g", &p), &p)), |_| None);
    s.applied(device("d"), shown(1), shown(2));
    s.save(&dir).unwrap();

    let mut s = GameSession::load(&dir);
    assert!(s.switch(None, |_| None).is_empty(), "not connected yet");
    assert_eq!(s.devices.len(), 1);
    assert_eq!(s.switch(None, |_| Some(shown(2))).len(), 1);
    s.save(&dir).unwrap();
    assert!(!dir.join("game-session.json").exists());
    std::fs::remove_dir_all(dir).unwrap();
}
