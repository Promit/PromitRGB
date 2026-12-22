//! PromitRGB's logic, independent of the UI toolkit.
//!
//! The app crate renders this state and turns user input into calls here. Keeping the
//! logic out of the views means the UI can be redesigned without touching behaviour, and
//! the behaviour is unit-tested without a window.

pub mod backend;
pub mod device;
pub mod device_settings;
pub mod drivers;
pub mod edit;
pub mod games;
pub mod ids;
pub mod layout;
pub mod layout_file;
pub mod live;
pub mod modes;
pub mod palette;
pub mod preset_file;
pub mod presets;
pub mod profile_bundle;
pub mod profiles;
pub mod schemas;
pub mod server;
pub mod settings;
pub mod store;

pub use orgb_proto::{Color, Controller};
