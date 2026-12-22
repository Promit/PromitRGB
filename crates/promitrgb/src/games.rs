//! Games: watching for the listed ones, switching to a game's profile while it runs, and
//! putting the lighting back after. The rules are in [`promitrgb_core::games`].

use std::path::Path;
use std::time::Duration;

use gpui_kit::*;
use promitrgb_core::device::{DeviceKey, DeviceRef};
use promitrgb_core::games::{ChangedDevice, Game, GameMatch, GameSession, Games, Running, Shown};
use promitrgb_core::settings::config_dir;
use promitrgb_sys::{ProgramEvent, ProgramWatch};

use crate::app::PromitApp;
use crate::presets::Renaming;
use crate::profiles::EntryState;

/// How long after a game ends its lighting is put back, so a game that restarts itself
/// (or is started again at once) doesn't make the lights flicker.
const AFTER_END: Duration = Duration::from_secs(5);

/// The list of games, and what's on because of one.
pub struct GameState {
    pub list: Games,
    pub running: Running,
    pub session: GameSession,
    /// Why the last change failed, shown on the Games page.
    pub error: Option<String>,
    /// Only while a game in the list is on.
    watch: Option<ProgramWatch>,
    /// The file names `watch` looks for.
    watched: Vec<String>,
    /// What's running is known; until then nothing is switched or put back.
    ready: bool,
    events: async_channel::Sender<ProgramEvent>,
}

impl GameState {
    /// Loads the list and starts watching.
    pub fn new(cx: &mut Context<PromitApp>) -> Self {
        let (events, received) = async_channel::unbounded();
        cx.spawn(async move |this, cx| {
            while let Ok(ev) = received.recv().await {
                if this
                    .update(cx, |app, cx| app.on_program_event(ev, cx))
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        let mut state = Self {
            list: Games::load(&config_dir()),
            running: Running::default(),
            session: GameSession::load(&config_dir()),
            error: None,
            watch: None,
            watched: Vec::new(),
            ready: true,
            events,
        };
        state.update_watch();
        state
    }

    /// Watches for the games that are on now; for none, nothing runs at all.
    fn update_watch(&mut self) {
        let names = self.list.watched_names();
        if names == self.watched {
            return;
        }
        self.watched = names.clone();
        self.watch = None;
        if !names.is_empty() {
            let events = self.events.clone();
            self.watch = ProgramWatch::new(names, move |ev| {
                let _ = events.try_send(ev);
            });
        }
        if self.watch.is_some() {
            // Its first event says what's running.
            self.ready = false;
        } else {
            self.running = Running::default();
            self.ready = true;
        }
    }
}

impl PromitApp {
    fn on_program_event(&mut self, ev: ProgramEvent, cx: &mut Context<Self>) {
        match ev {
            ProgramEvent::Scanned(found) => {
                let found = found.into_iter().map(|p| (p.pid, p.path)).collect();
                self.games.running.scanned(found);
                self.games.ready = true;
            }
            ProgramEvent::Started(p) => self.games.running.started(p.pid, p.path),
            ProgramEvent::Ended(pid) => {
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(AFTER_END).await;
                    this.update(cx, |app, cx| {
                        app.games.running.ended(pid);
                        app.sync_game_lighting(cx);
                    })
                    .ok();
                })
                .detach();
                return;
            }
        }
        self.sync_game_lighting(cx);
    }

    /// Brings the devices in line with the game that's running: applies its profile to
    /// each device it includes, once, and puts back what an earlier game changed. Called
    /// when a game starts or ends, the list changes, and devices connect.
    pub fn sync_game_lighting(&mut self, cx: &mut Context<Self>) {
        if !self.games.ready {
            return;
        }
        let was = self.games.session.clone();
        let on = self
            .games
            .list
            .current(&self.games.running, |id| self.profiles.get(id).is_some());
        let profile = on
            .as_ref()
            .and_then(|o| self.profiles.get(&o.profile_id))
            .cloned();
        let files = &self.files;
        let put_back = self
            .games
            .session
            .switch(on.zip(profile.as_ref()), |device| {
                files
                    .iter()
                    .find(|(k, _)| k.id() == device.id)
                    .and_then(|(_, f)| Shown::saved(&f.lighting))
            });
        let mut changed = Vec::new();
        for d in put_back {
            changed.extend(self.put_back(d));
        }
        for e in profile.iter().flat_map(|p| &p.entries) {
            if !self.games.session.wants(&e.device.id) || self.entry_state(e) != EntryState::Ready {
                continue;
            }
            let Some((key, state)) = self
                .key_for(&e.device)
                .and_then(|k| Some((k.clone(), self.working_state(&k)?)))
            else {
                continue;
            };
            let before = Shown::new(&self.device_file(&key).lighting, state);
            if self.apply_preset_to(&key, &e.preset_id)
                && let Some(now) = Shown::saved(&self.device_file(&key).lighting)
            {
                self.games.session.applied(e.device.clone(), before, now);
                changed.push(key);
            }
        }
        if self.games.session != was {
            if self.games.session.on != was.on {
                match self.games.session.on.as_ref() {
                    Some(o) => log::info!(
                        "game running: {}",
                        self.games.list.get(&o.game_id).map_or("", |g| &g.name)
                    ),
                    None => log::info!("no game running"),
                }
            }
            if let Err(e) = self.games.session.save(&config_dir()) {
                log::warn!("couldn't save what to put back after the game: {e}");
            }
            self.flush_device_files();
        }
        if self.selected.as_ref().is_some_and(|k| changed.contains(k)) {
            // The shown device's controls follow at the next render.
            self.color_selection = None;
            self.mode_color_index = 0;
            self.speed_synced = None;
            self.picker_synced = None;
        }
        cx.notify();
    }

    /// Puts a device back to what it showed before a game. One that isn't connected
    /// shows it when it next is.
    fn put_back(&mut self, d: ChangedDevice) -> Option<DeviceKey> {
        let key = self.files.keys().find(|k| k.id() == d.device.id)?.clone();
        let connected = self.store.by_key(&key).is_some();
        let f = self.device_file(&key);
        f.lighting.active = d
            .before
            .preset_id
            .and_then(|id| f.lighting.preset_by_id(&id))
            .map(|p| p.name.clone());
        if connected {
            self.apply_state(&key, &d.before.state, true);
            self.note_working_state_with_settings(&key, &d.before.state.settings);
        } else {
            f.lighting.current = Some(d.before.state);
            self.editors.remove(&key);
            self.unsaved_files.insert(key.clone());
        }
        Some(key)
    }

    /// The user applied a profile to these devices: a game ending doesn't undo that.
    pub(crate) fn keep_from_games(&mut self, devices: impl Iterator<Item = DeviceRef>) {
        let was = self.games.session.clone();
        for d in devices {
            self.games.session.take_over(&d.id);
        }
        if self.games.session != was
            && let Err(e) = self.games.session.save(&config_dir())
        {
            log::warn!("couldn't save the game session: {e}");
        }
    }

    // ---- the list ----

    /// Saves the list after a change, and acts on it.
    fn games_changed(&mut self, cx: &mut Context<Self>) {
        self.games.error = self
            .games
            .list
            .save(&config_dir())
            .err()
            .map(|e| format!("Couldn't save the games: {e}"));
        self.games.update_watch();
        self.sync_game_lighting(cx);
    }

    pub fn add_game(&mut self, name: &str, program: &Path, cx: &mut Context<Self>) {
        if self.games.list.add(name, program) {
            self.games_changed(cx);
        } else {
            self.games.error = Some(format!("{} is already in the list.", program.display()));
            cx.notify();
        }
    }

    /// Asks for a game's program file and adds it, named after the file.
    pub fn browse_for_game(&mut self, cx: &mut Context<Self>) {
        let answer = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Add".into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = answer.await else {
                return;
            };
            this.update(cx, |app, cx| {
                for p in paths {
                    if p.extension().is_none_or(|x| !x.eq_ignore_ascii_case("exe")) {
                        app.games.error = Some("Pick the game's .exe file.".into());
                        cx.notify();
                        continue;
                    }
                    let name = p
                        .file_stem()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    app.add_game(&name, &p, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// Changes a game in the list.
    pub fn edit_game(&mut self, id: &str, edit: impl FnOnce(&mut Game), cx: &mut Context<Self>) {
        if let Some(g) = self.games.list.get_mut(id) {
            edit(g);
            self.games_changed(cx);
        }
    }

    /// Turns matching only in the game's own folder on or off.
    pub fn toggle_game_folder(&mut self, id: &str, cx: &mut Context<Self>) {
        self.edit_game(
            id,
            |g| {
                let GameMatch::Exe { only_folder, .. } = &mut g.found_by;
                *only_folder = !*only_folder;
            },
            cx,
        );
    }

    pub fn remove_game(&mut self, id: &str, cx: &mut Context<Self>) {
        self.games.list.games.retain(|g| g.id != id);
        self.games_changed(cx);
    }

    pub fn start_game_rename(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(name) = self.games.list.get(id).map(|g| g.name.clone()) {
            self.begin_rename(Renaming::Game(id.to_string()), name, window, cx);
        }
    }
}
