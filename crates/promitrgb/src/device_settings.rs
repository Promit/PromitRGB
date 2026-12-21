//! Changing the shown device's own settings (DPI, polling rate and the like), as its
//! OpenRGB driver describes them. See [`promitrgb_core::device_settings`].

use gpui_kit::component::input::InputState;
use gpui_kit::*;
use promitrgb_core::backend::Command;
use promitrgb_core::device::DeviceKey;
use promitrgb_core::device_settings::{Setting, SettingValue, parse};

use crate::app::PromitApp;

/// The setting whose number is being typed, and the field it is typed in.
pub struct SettingEdit {
    pub device: DeviceKey,
    pub key: String,
}

impl PromitApp {
    /// The shown device's settings, in the driver's order.
    pub fn shown_settings(&self) -> Vec<Setting> {
        self.shown_device()
            .map(|d| parse(&d.controller.configuration))
            .unwrap_or_default()
    }

    /// Sends a new value for one of the shown device's settings. The device's answer
    /// (it may round the value) comes back as a device update.
    pub fn set_device_setting(&mut self, key: &str, value: SettingValue, cx: &mut Context<Self>) {
        let Some(d) = self.shown_device() else {
            return;
        };
        let current = parse(&d.controller.configuration)
            .into_iter()
            .find(|s| s.key == key)
            .map(|s| s.value);
        if current.as_ref() == Some(&value) {
            return;
        }
        let id = d.id;
        let device_key = d.key.clone();
        self.send(Command::SetDeviceSetting {
            id,
            key: key.to_owned(),
            value: value.to_json(),
        });
        self.note_setting_change(&device_key, key, &value);
        cx.notify();
    }

    /// Moves a setting one step up or down (or through its list of choices).
    pub fn step_device_setting(&mut self, key: &str, dir: i64, cx: &mut Context<Self>) {
        let next = self
            .shown_settings()
            .into_iter()
            .find(|s| s.key == key)
            .and_then(|s| s.stepped(dir));
        if let Some(v) = next {
            self.set_device_setting(key, v, cx);
        }
    }

    /// Turns a number setting's value into a text field to type a new one.
    pub fn edit_device_setting(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(device) = self.selected.clone() else {
            return;
        };
        let Some(SettingValue::Integer(n)) = self
            .shown_settings()
            .into_iter()
            .find(|s| s.key == key)
            .map(|s| s.value)
        else {
            return;
        };
        self.setting_edit = Some(SettingEdit {
            device,
            key: key.to_owned(),
        });
        self.setting_input.update(cx, |input: &mut InputState, cx| {
            input.set_value(n.to_string(), window, cx);
            input.focus(window, cx);
        });
        cx.notify();
    }

    /// Ends typing (Enter or leaving the field): sends the number, fitted to the
    /// setting's range and step. Anything that isn't a number is dropped.
    pub fn commit_device_setting(&mut self, cx: &mut Context<Self>) {
        let Some(edit) = self.setting_edit.take() else {
            return;
        };
        cx.notify();
        if self.selected.as_ref() != Some(&edit.device) {
            return;
        }
        let text = self.setting_input.read(cx).value().trim().to_string();
        let Ok(n) = text.parse::<i64>() else {
            return;
        };
        let Some(setting) = self
            .shown_settings()
            .into_iter()
            .find(|s| s.key == edit.key)
        else {
            return;
        };
        self.set_device_setting(&edit.key, setting.coerce(n), cx);
    }

    /// Whether this setting's number is being typed.
    pub fn editing_setting(&self, key: &str) -> bool {
        self.setting_edit
            .as_ref()
            .is_some_and(|e| e.key == key && self.selected.as_ref() == Some(&e.device))
    }
}
