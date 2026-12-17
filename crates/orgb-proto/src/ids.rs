//! Packet IDs and ACK status codes, from the SDK doc's "Packet IDs" and ACK tables.

macro_rules! packet_ids {
    ($( $name:ident = $value:literal ),* $(,)?) => {
        /// The `pkt_id` field of a packet header.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        #[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
        pub enum PacketId {
            $( $name, )*
            /// An ID this crate doesn't know. Kept so unknown packets can be skipped or logged.
            Unknown(u32),
        }

        impl PacketId {
            /// Every ID the crate knows, in table order.
            pub const ALL: &'static [PacketId] = &[ $( PacketId::$name, )* ];

            pub fn from_u32(v: u32) -> Self {
                match v {
                    $( $value => PacketId::$name, )*
                    other => PacketId::Unknown(other),
                }
            }

            pub fn as_u32(self) -> u32 {
                match self {
                    $( PacketId::$name => $value, )*
                    PacketId::Unknown(v) => v,
                }
            }
        }
    };
}

packet_ids! {
    RequestControllerCount = 0,
    RequestControllerData = 1,
    Ack = 10,
    RequestProtocolVersion = 40,
    SetClientName = 50,
    SetServerName = 51,
    SetClientFlags = 52,
    SetServerFlags = 53,
    SetClientHostname = 54,
    SetServerHostname = 55,
    DeviceListUpdated = 100,
    DetectionStarted = 101,
    DetectionProgressChanged = 102,
    DetectionComplete = 103,
    GetI2cBusInfo = 120,
    GetHidDeviceInfo = 121,
    GetUsbDeviceInfo = 122,
    GetSerialPorts = 123,
    GetUsbSerialPorts = 124,
    RequestRescanDevices = 140,
    ProfileManagerGetProfileList = 150,
    ProfileManagerSaveProfile = 151,
    ProfileManagerLoadProfile = 152,
    ProfileManagerDeleteProfile = 153,
    ProfileManagerUploadProfile = 154,
    ProfileManagerDownloadProfile = 155,
    ProfileManagerGetActiveProfile = 156,
    ProfileManagerActiveProfileChanged = 157,
    ProfileManagerProfileLoaded = 158,
    ProfileManagerProfileAboutToLoad = 159,
    ProfileManagerProfileListUpdated = 160,
    ProfileManagerClearActiveProfile = 161,
    PluginManagerGetPluginList = 200,
    PluginManagerPluginSpecific = 201,
    SettingsManagerGetSettings = 250,
    SettingsManagerGetSettingsSchema = 251,
    SettingsManagerModifySettings = 252,
    SettingsManagerSetSettings = 253,
    SettingsManagerSaveSettings = 254,
    LogManagerClearLogBuffer = 300,
    LogManagerGetLogBuffer = 301,
    LogManagerGetLogLevel = 302,
    LogManagerSetLogLevel = 303,
    LogManagerLoggedEntry = 304,
    RgbControllerResizeZone = 1000,
    RgbControllerClearSegments = 1001,
    RgbControllerAddSegment = 1002,
    RgbControllerConfigureZone = 1003,
    RgbControllerConfigureDevice = 1004,
    RgbControllerSetHidden = 1005,
    RgbControllerUpdateLeds = 1050,
    RgbControllerUpdateZoneLeds = 1051,
    RgbControllerUpdateSingleLed = 1052,
    RgbControllerSetCustomMode = 1100,
    RgbControllerUpdateMode = 1101,
    RgbControllerSaveMode = 1102,
    RgbControllerUpdateZoneMode = 1103,
    RgbControllerSetDeviceSpecificConfiguration = 1130,
    RgbControllerSetDeviceSpecificZoneConfiguration = 1131,
    RgbControllerSignalUpdate = 1150,
}

/// Status code carried in an ACK packet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum AckStatus {
    Ok,
    ErrorGeneric,
    ErrorUnsupported,
    ErrorNotAllowed,
    ErrorInvalidId,
    ErrorInvalidData,
    Unknown(u32),
}

impl AckStatus {
    pub fn from_u32(v: u32) -> Self {
        match v {
            0 => Self::Ok,
            1 => Self::ErrorGeneric,
            2 => Self::ErrorUnsupported,
            3 => Self::ErrorNotAllowed,
            4 => Self::ErrorInvalidId,
            5 => Self::ErrorInvalidData,
            other => Self::Unknown(other),
        }
    }

    pub fn as_u32(self) -> u32 {
        match self {
            Self::Ok => 0,
            Self::ErrorGeneric => 1,
            Self::ErrorUnsupported => 2,
            Self::ErrorNotAllowed => 3,
            Self::ErrorInvalidId => 4,
            Self::ErrorInvalidData => 5,
            Self::Unknown(v) => v,
        }
    }

    pub fn is_ok(self) -> bool {
        self == Self::Ok
    }
}
