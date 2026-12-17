//! Smaller records: plugin list entries, log entries and the device-info lists.

use crate::Error;
use crate::wire::{Reader, Writer};

/// One server plugin (`PLUGINMANAGER_GET_PLUGIN_LIST`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Plugin {
    pub name: String,
    pub description: String,
    pub version: String,
    pub index: u32,
    pub protocol_version: u32,
}

impl Plugin {
    pub(crate) fn read(r: &mut Reader<'_>) -> Result<Self, Error> {
        Ok(Self {
            name: r.string16()?,
            description: r.string16()?,
            version: r.string16()?,
            index: r.u32()?,
            protocol_version: r.u32()?,
        })
    }

    pub(crate) fn write(&self, w: &mut Writer) {
        w.string16(&self.name);
        w.string16(&self.description);
        w.string16(&self.version);
        w.u32(self.index);
        w.u32(self.protocol_version);
    }
}

/// A server log line (`LOGMANAGER_LOGGED_ENTRY`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct LogEntry {
    pub level: u32,
    pub line: u32,
    pub timestamp: u32,
    pub filename: String,
    pub text: String,
}

/// One HID device (`GET_HID_DEVICE_INFO`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct HidDeviceInfo {
    pub vendor_id: u16,
    pub product_id: u16,
    pub release_number: u16,
    pub usage_page: u16,
    pub usage: u16,
    pub interface_number: i32,
    pub serial_number: String,
    pub manufacturer: String,
    pub product: String,
    pub path: String,
}

impl HidDeviceInfo {
    pub(crate) fn read(r: &mut Reader<'_>) -> Result<Self, Error> {
        Ok(Self {
            vendor_id: r.u16()?,
            product_id: r.u16()?,
            release_number: r.u16()?,
            usage_page: r.u16()?,
            usage: r.u16()?,
            interface_number: r.i32()?,
            serial_number: r.string16()?,
            manufacturer: r.string16()?,
            product: r.string16()?,
            path: r.string16()?,
        })
    }

    pub(crate) fn write(&self, w: &mut Writer) {
        w.u16(self.vendor_id);
        w.u16(self.product_id);
        w.u16(self.release_number);
        w.u16(self.usage_page);
        w.u16(self.usage);
        w.i32(self.interface_number);
        w.string16(&self.serial_number);
        w.string16(&self.manufacturer);
        w.string16(&self.product);
        w.string16(&self.path);
    }
}

/// One USB device (`GET_USB_DEVICE_INFO`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct UsbDeviceInfo {
    pub vendor_id: u16,
    pub product_id: u16,
    pub serial_number: String,
    pub manufacturer: String,
    pub product: String,
}

impl UsbDeviceInfo {
    pub(crate) fn read(r: &mut Reader<'_>) -> Result<Self, Error> {
        Ok(Self {
            vendor_id: r.u16()?,
            product_id: r.u16()?,
            serial_number: r.string16()?,
            manufacturer: r.string16()?,
            product: r.string16()?,
        })
    }

    pub(crate) fn write(&self, w: &mut Writer) {
        w.u16(self.vendor_id);
        w.u16(self.product_id);
        w.string16(&self.serial_number);
        w.string16(&self.manufacturer);
        w.string16(&self.product);
    }
}

/// One USB serial port (`GET_USB_SERIAL_PORTS`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct UsbSerialPortInfo {
    pub vendor_id: u16,
    pub product_id: u16,
    pub port_path: String,
    pub usb_path: String,
}

impl UsbSerialPortInfo {
    pub(crate) fn read(r: &mut Reader<'_>) -> Result<Self, Error> {
        Ok(Self {
            vendor_id: r.u16()?,
            product_id: r.u16()?,
            port_path: r.string16()?,
            usb_path: r.string16()?,
        })
    }

    pub(crate) fn write(&self, w: &mut Writer) {
        w.u16(self.vendor_id);
        w.u16(self.product_id);
        w.string16(&self.port_path);
        w.string16(&self.usb_path);
    }
}
