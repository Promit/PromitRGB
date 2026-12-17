//! Bit flags from the SDK doc and the RGBController API doc.
//!
//! Unknown bits are kept (`from_bits_retain`), so flags round-trip unchanged.

use bitflags::bitflags;

bitflags! {
    /// Sent by the client in `SET_CLIENT_FLAGS`.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
    #[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize), serde(transparent))]
    pub struct ClientFlags: u32 {
        const SUPPORTS_RGBCONTROLLER = 1 << 0;
        const SUPPORTS_LOGMANAGER = 1 << 1;
        const SUPPORTS_PROFILEMANAGER = 1 << 2;
        const SUPPORTS_PLUGINMANAGER = 1 << 3;
        const SUPPORTS_SETTINGSMANAGER = 1 << 4;
        const REQUEST_LOCAL_CLIENT = 1 << 16;
        const _ = !0;
    }
}

bitflags! {
    /// Sent by the server in `SET_SERVER_FLAGS`.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
    #[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize), serde(transparent))]
    pub struct ServerFlags: u32 {
        const SUPPORTS_RGBCONTROLLER = 1 << 0;
        const SUPPORTS_LOGMANAGER = 1 << 1;
        const SUPPORTS_PROFILEMANAGER = 1 << 2;
        const SUPPORTS_PLUGINMANAGER = 1 << 3;
        const SUPPORTS_SETTINGSMANAGER = 1 << 4;
        const SUPPORTS_DETECTION = 1 << 5;
        const SUPPORTS_DEVICE_INFO = 1 << 6;
        const LOCAL_CLIENT = 1 << 16;
        const _ = !0;
    }
}

bitflags! {
    /// An RGBController's `flags` field.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
    #[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize), serde(transparent))]
    pub struct ControllerFlags: u32 {
        const LOCAL = 1 << 0;
        const REMOTE = 1 << 1;
        const VIRTUAL = 1 << 2;
        const HIDDEN = 1 << 3;
        const RESET_BEFORE_UPDATE = 1 << 8;
        const MANUALLY_CONFIGURABLE_NAME = 1 << 16;
        const MANUALLY_CONFIGURABLE_DEVICE_SPECIFIC = 1 << 17;
        const MANUALLY_CONFIGURED_NAME = 1 << 24;
        const MANUALLY_CONFIGURED_DEVICE_SPECIFIC = 1 << 25;
        const _ = !0;
    }
}

bitflags! {
    /// A zone's `flags` field.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
    #[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize), serde(transparent))]
    pub struct ZoneFlags: u32 {
        const MANUALLY_CONFIGURABLE_SIZE_EFFECTS_ONLY = 1 << 0;
        const MANUALLY_CONFIGURABLE_SIZE = 1 << 1;
        const MANUALLY_CONFIGURABLE_NAME = 1 << 2;
        const MANUALLY_CONFIGURABLE_TYPE = 1 << 3;
        const MANUALLY_CONFIGURABLE_MATRIX_MAP = 1 << 4;
        const MANUALLY_CONFIGURABLE_SEGMENTS = 1 << 5;
        const MANUALLY_CONFIGURABLE_DEVICE_SPECIFIC = 1 << 6;
        const MANUALLY_CONFIGURED_SIZE = 1 << 12;
        const MANUALLY_CONFIGURED_NAME = 1 << 13;
        const MANUALLY_CONFIGURED_TYPE = 1 << 14;
        const MANUALLY_CONFIGURED_MATRIX_MAP = 1 << 15;
        const MANUALLY_CONFIGURED_SEGMENTS = 1 << 16;
        const MANUALLY_CONFIGURED_DEVICE_SPECIFIC = 1 << 17;
        const GEOMETRY_MAY_CHANGE = 1 << 24;
        const _ = !0;
    }
}

bitflags! {
    /// A segment's `flags` field.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
    #[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize), serde(transparent))]
    pub struct SegmentFlags: u32 {
        const GROUP_START = 1 << 0;
        const GROUP_MEMBER = 1 << 1;
        const _ = !0;
    }
}

bitflags! {
    /// A mode's `flags` field: which settings the mode offers.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
    #[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize), serde(transparent))]
    pub struct ModeFlags: u32 {
        const HAS_SPEED = 1 << 0;
        const HAS_DIRECTION_LR = 1 << 1;
        const HAS_DIRECTION_UD = 1 << 2;
        const HAS_DIRECTION_HV = 1 << 3;
        const HAS_BRIGHTNESS = 1 << 4;
        const HAS_PER_LED_COLOR = 1 << 5;
        const HAS_MODE_SPECIFIC_COLOR = 1 << 6;
        const HAS_RANDOM_COLOR = 1 << 7;
        const MANUAL_SAVE = 1 << 8;
        const AUTOMATIC_SAVE = 1 << 9;
        const ALWAYS_ENTIRE_DEVICE = 1 << 10;
        const _ = !0;
    }
}
