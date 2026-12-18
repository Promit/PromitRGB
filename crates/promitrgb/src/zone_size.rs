//! Zone sizes: how many LEDs are plugged into a resizable zone (a motherboard's
//! addressable header, a controller channel).
//!
//! The device page shows the size of the zone on show in a number field; Enter or "Set"
//! sends it. OpenRGB keeps the size in its configuration, and some devices store it
//! themselves (the ASRock Polychrome boards rewrite their LED-count table), so a size is
//! only sent when the user asks.

use gpui_kit::*;
use promitrgb_core::backend::Command;
use promitrgb_core::device::DeviceKey;

use crate::app::PromitApp;

/// The zone the size field is showing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZoneSizeTarget {
    pub key: DeviceKey,
    pub zone: usize,
    /// The zone's size when the field was last filled in from it.
    pub size: u32,
}

impl PromitApp {
    /// Points the size field at `zone` of the shown device, filling it in when the zone
    /// or its size changed (a different tab, or the server's answer to a resize).
    pub fn sync_zone_size(
        &mut self,
        target: Option<ZoneSizeTarget>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.zone_size_target == target {
            return;
        }
        if let Some(t) = &target {
            let text = t.size.to_string();
            self.zone_size_input
                .update(cx, |i, cx| i.set_value(text, window, cx));
        }
        self.zone_size_error = None;
        self.zone_size_target = target;
    }

    /// Sends the size in the field, if it's a new one the zone allows.
    pub fn commit_zone_size(&mut self, cx: &mut Context<Self>) {
        let Some(t) = self.zone_size_target.clone() else {
            return;
        };
        let Some(d) = self.store.by_key(&t.key) else {
            return;
        };
        let Some(z) = d.controller.zones.get(t.zone) else {
            return;
        };
        let (min, max, id) = (z.leds_min, z.leds_max, d.id);
        let text = self.zone_size_input.read(cx).value().trim().to_string();
        match text.parse::<u32>() {
            Ok(n) if (min..=max).contains(&n) => {
                self.zone_size_error = None;
                if n != z.leds_count {
                    self.send(Command::ResizeZone {
                        id,
                        zone: t.zone as u32,
                        size: n,
                    });
                }
            }
            _ => {
                self.zone_size_error = Some(format!("Enter a number from {min} to {max}."));
            }
        }
        cx.notify();
    }
}
