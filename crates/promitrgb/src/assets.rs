//! The app's assets: PromitRGB's own icons, then the component library's.

use std::borrow::Cow;

use gpui_kit::{AssetSource, Result, SharedString};

/// Our icons (Lucide, ISC licence; see `assets/icons/LICENSE-LUCIDE`).
const OWN: &[(&str, &[u8])] = &[
    (
        "icons/bookmark.svg",
        include_bytes!("../assets/icons/bookmark.svg"),
    ),
    (
        "icons/cable.svg",
        include_bytes!("../assets/icons/cable.svg"),
    ),
    (
        "icons/circle-pause.svg",
        include_bytes!("../assets/icons/circle-pause.svg"),
    ),
    (
        "icons/gamepad-2.svg",
        include_bytes!("../assets/icons/gamepad-2.svg"),
    ),
    (
        "icons/headphones.svg",
        include_bytes!("../assets/icons/headphones.svg"),
    ),
    (
        "icons/power.svg",
        include_bytes!("../assets/icons/power.svg"),
    ),
    (
        "icons/keyboard.svg",
        include_bytes!("../assets/icons/keyboard.svg"),
    ),
    (
        "icons/layers.svg",
        include_bytes!("../assets/icons/layers.svg"),
    ),
    (
        "icons/lightbulb.svg",
        include_bytes!("../assets/icons/lightbulb.svg"),
    ),
    (
        "icons/monitor.svg",
        include_bytes!("../assets/icons/monitor.svg"),
    ),
    (
        "icons/mouse.svg",
        include_bytes!("../assets/icons/mouse.svg"),
    ),
    ("icons/plug.svg", include_bytes!("../assets/icons/plug.svg")),
    (
        "icons/server.svg",
        include_bytes!("../assets/icons/server.svg"),
    ),
    (
        "icons/sliders-horizontal.svg",
        include_bytes!("../assets/icons/sliders-horizontal.svg"),
    ),
    (
        "icons/sun-moon.svg",
        include_bytes!("../assets/icons/sun-moon.svg"),
    ),
    (
        "icons/unplug.svg",
        include_bytes!("../assets/icons/unplug.svg"),
    ),
];

#[derive(Debug, Default)]
pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if let Some((_, bytes)) = OWN.iter().find(|(p, _)| *p == path) {
            return Ok(Some(Cow::Borrowed(bytes)));
        }
        gpui_kit::assets::Assets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut out = gpui_kit::assets::Assets.list(path)?;
        out.extend(
            OWN.iter()
                .filter(|(p, _)| p.starts_with(path))
                .map(|(p, _)| SharedString::from(*p)),
        );
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_in_use_load() {
        for path in [
            "icons/pause.svg",
            "icons/play.svg",
            "icons/circle-pause.svg",
        ] {
            assert!(
                matches!(Assets.load(path), Ok(Some(_))),
                "{path} is missing"
            );
        }
    }
}
