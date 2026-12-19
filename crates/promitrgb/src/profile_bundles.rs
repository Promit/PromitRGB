//! Exporting a profile with its presets as one file, and importing such a file (see
//! [`promitrgb_core::profile_bundle`]).

use std::path::Path;

use gpui_kit::*;
use promitrgb_core::device::{DeviceKey, DeviceRef};
use promitrgb_core::preset_file::{Duplicates, SourceDevice};
use promitrgb_core::presets::Preset;
use promitrgb_core::profile_bundle::{BundleEntry, NoDevice, ProfileBundle};
use promitrgb_core::profiles::{Profile, ProfileEntry};

use crate::app::PromitApp;
use crate::presets::{dialog_dir, safe_file_name};

/// A bundle to import, with the device each entry goes to and the entries left out.
struct Plan {
    bundle: ProfileBundle,
    /// Entry index and the device it goes to.
    matched: Vec<(usize, DeviceKey)>,
    /// What was left out, and why, for the message afterwards.
    skipped: Vec<String>,
}

impl PromitApp {
    /// Asks where to save, then writes the shown profile and its presets as one file.
    /// Devices that aren't connected (or lost their preset) are left out, and listed.
    pub fn export_profile(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(profile) = self
            .selected_profile
            .as_deref()
            .and_then(|id| self.profiles.get(id))
            .cloned()
        else {
            return;
        };
        self.load_profile_device_files();
        let mut entries = Vec::new();
        let mut skipped = Vec::new();
        for e in &profile.entries {
            let key = self.key_for(&e.device);
            let Some((key, d)) = key.and_then(|k| self.store.by_key(&k).map(|d| (k, d))) else {
                skipped.push(format!("{} (not connected)", e.device.name));
                continue;
            };
            let led_count = d.led_count();
            let Some(f) = self.files.get(&key) else {
                continue;
            };
            let Some(p) = f.lighting.preset_by_id(&e.preset_id) else {
                skipped.push(format!("{} (its preset no longer exists)", e.device.name));
                continue;
            };
            entries.push(BundleEntry {
                device: SourceDevice {
                    vendor: key.vendor.clone(),
                    name: key.name.clone(),
                    led_count,
                },
                device_id: Some(key.id()),
                // Group keys included, as in a preset file.
                preset: Preset {
                    lighting: f.lighting.lighting_for(p),
                    ..p.clone()
                },
            });
        }
        let bundle = ProfileBundle::new(&profile.id, &profile.name, entries);
        let name = safe_file_name(&profile.name, "Profile", "promitrgb-profile.json");
        let answer = cx.prompt_for_new_path(&dialog_dir(), Some(&name));
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(path))) = answer.await else {
                return;
            };
            let result = bundle.save(&path);
            this.update(cx, |app, cx| {
                app.profile_error = match result {
                    Err(e) => Some(format!("Couldn't export the profile: {e}")),
                    Ok(()) if !skipped.is_empty() => {
                        Some(format!("Exported without {}.", skipped.join(", ")))
                    }
                    Ok(()) => None,
                };
                log::info!("exported profile to {}", path.display());
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Asks for a profile file, then imports it: its presets go to the matching devices
    /// here, and the profile is added. If any of its presets (or the profile) are already
    /// here, asks whether to overwrite them or keep what's here.
    pub fn import_profile(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let answer = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Import".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = answer.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let loaded = ProfileBundle::load(&path);
            this.update_in(cx, |app, window, cx| match loaded {
                Ok(bundle) => app.plan_profile_import(bundle, window, cx),
                Err(e) => {
                    app.profile_error = Some(format!("Couldn't import {}: {e}", file_name(&path)));
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn plan_profile_import(
        &mut self,
        bundle: ProfileBundle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.load_profile_device_files();
        let here: Vec<DeviceRef> = self
            .store
            .devices()
            .iter()
            .filter(|d| !self.is_paused(&d.key))
            .map(|d| d.key.to_ref())
            .collect();
        let mut matched = Vec::new();
        let mut skipped = Vec::new();
        for (i, e) in bundle.entries.iter().enumerate() {
            let key = match e.pick(&here) {
                Ok(d) => self.key_for(d),
                Err(NoDevice::Missing) => {
                    skipped.push(format!("{} (not connected)", e.device.name));
                    continue;
                }
                Err(NoDevice::Ambiguous) => {
                    skipped.push(format!("{} (more than one here)", e.device.name));
                    continue;
                }
            };
            let Some((key, count)) =
                key.and_then(|k| self.store.by_key(&k).map(|d| (k, d.led_count())))
            else {
                continue;
            };
            if let Err(err) = e.check_fits(count) {
                skipped.push(format!("{} ({err})", e.device.name));
                continue;
            }
            matched.push((i, key));
        }
        let duplicates = self.profiles.get(&bundle.profile_id).is_some()
            || matched.iter().any(|(i, key)| {
                self.files
                    .get(key)
                    .is_some_and(|f| f.lighting.has_preset_id(&bundle.entries[*i].preset.id))
            });
        let plan = Plan {
            bundle,
            matched,
            skipped,
        };
        if !duplicates {
            self.finish_profile_import(plan, Duplicates::Preserve, cx);
            return;
        }
        let answer = window.prompt(
            PromptLevel::Info,
            &format!("\"{}\" is partly here already", plan.bundle.name),
            Some(
                "Some of its presets are already on your devices. Overwrite replaces them \
                 with the ones in the file. Keep existing leaves yours as they are, and \
                 adds any that differ from the file as copies.",
            ),
            &[
                PromptButton::Other("Overwrite".into()),
                PromptButton::Other("Keep existing".into()),
                PromptButton::Cancel("Cancel".into()),
            ],
            cx,
        );
        cx.spawn(async move |this, cx| {
            let duplicates = match answer.await {
                Ok(0) => Duplicates::Overwrite,
                Ok(1) => Duplicates::Preserve,
                _ => return,
            };
            this.update(cx, |app, cx| {
                app.finish_profile_import(plan, duplicates, cx)
            })
            .ok();
        })
        .detach();
    }

    fn finish_profile_import(
        &mut self,
        plan: Plan,
        duplicates: Duplicates,
        cx: &mut Context<Self>,
    ) {
        let Plan {
            bundle,
            matched,
            skipped,
        } = plan;
        let mut entries = Vec::new();
        for (i, key) in matched {
            // Keep edits made since the last change before presets change under them.
            self.note_working_state_for(&key);
            let preset = bundle.entries[i].preset.clone();
            let f = self.device_file(&key);
            let (_, preset_id, preset) = f.lighting.import_bundled(preset, duplicates);
            self.unsaved_files.insert(key.clone());
            entries.push(ProfileEntry {
                device: key.to_ref(),
                preset_id,
                preset,
            });
        }
        self.flush_device_files();

        let existing = self.profiles.get(&bundle.profile_id).cloned();
        let same = |p: &Profile| sorted(&p.entries) == sorted(&entries);
        let result = match (existing, duplicates) {
            (Some(mut p), Duplicates::Overwrite) => {
                let id = p.id.clone();
                p.entries = entries;
                let name = self.profiles.free_name(&bundle.name, Some(&id));
                self.profiles
                    .update(p)
                    .map_err(|e| e.to_string())
                    .and_then(|()| self.profiles.rename(&id, &name).map_err(|e| e.to_string()))
                    .map(|()| id)
            }
            (Some(p), Duplicates::Preserve) if same(&p) => Ok(p.id.clone()),
            (existing, _) => {
                let name = self.profiles.free_name(&bundle.name, None);
                let mut p = Profile {
                    entries,
                    ..Profile::new(&name)
                };
                // Keep the bundle's id when it's free, so importing again is recognised.
                if existing.is_none() && !bundle.profile_id.is_empty() {
                    p.id = bundle.profile_id.clone();
                }
                let id = p.id.clone();
                self.profiles.add(p).map_err(|e| e.to_string()).map(|()| id)
            }
        };
        match result {
            Ok(id) => {
                self.selected_profile = Some(id);
                self.profile_error = (!skipped.is_empty())
                    .then(|| format!("Imported without {}.", skipped.join(", ")));
                self.profiles_changed(cx);
            }
            Err(e) => self.profile_error = Some(format!("Couldn't save the profile: {e}")),
        }
        cx.notify();
    }
}

/// Entries in a fixed order, to compare two profiles.
fn sorted(entries: &[ProfileEntry]) -> Vec<(&str, &str)> {
    let mut v: Vec<_> = entries
        .iter()
        .map(|e| (e.device.id.as_str(), e.preset_id.as_str()))
        .collect();
    v.sort();
    v
}

fn file_name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| p.display().to_string())
}
