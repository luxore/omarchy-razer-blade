use crate::{display, hid, preferences};
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct Capability<T: Serialize> {
    pub available: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<T>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Status {
    pub schema_version: u8,
    pub device: Device,
    pub battery_health: Capability<hid::BatteryHealth>,
    pub power: Capability<hid::PowerState>,
    pub display: Capability<display::DisplayState>,
    pub fans: Capability<hid::FanState>,
    pub preferences: Capability<preferences::Preferences>,
    pub power_source: Capability<preferences::PowerSource>,
}

#[derive(Debug, Serialize)]
pub struct Device {
    pub name: &'static str,
    pub usb_id: &'static str,
    pub connected: bool,
    pub access: DeviceAccess,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceAccess {
    Ready,
    PermissionDenied,
    NotFound,
    Error,
}

impl<T: Serialize> Capability<T> {
    fn from_result(result: crate::error::Result<T>) -> Self {
        match result {
            Ok(value) => Self {
                available: true,
                value: Some(value),
                error: None,
            },
            Err(error) => Self {
                available: false,
                value: None,
                error: Some(error.to_string()),
            },
        }
    }
}

pub fn collect() -> Status {
    let hid = hid::BladeHid::discover();
    let connected = !matches!(hid, Err(crate::error::Error::DeviceNotFound));
    let access = match &hid {
        Ok(_) => DeviceAccess::Ready,
        Err(crate::error::Error::PermissionDenied) => DeviceAccess::PermissionDenied,
        Err(crate::error::Error::DeviceNotFound) => DeviceAccess::NotFound,
        Err(_) => DeviceAccess::Error,
    };
    let (battery_health, power, fans) = match hid {
        Ok(device) => (
            Capability::from_result(device.battery_health()),
            Capability::from_result(device.power_state()),
            Capability::from_result(device.fan_state()),
        ),
        Err(error) => {
            let message = error.to_string();
            (
                Capability {
                    available: false,
                    value: None,
                    error: Some(message.clone()),
                },
                Capability {
                    available: false,
                    value: None,
                    error: Some(message),
                },
                Capability {
                    available: false,
                    value: None,
                    error: Some("Razer Blade firmware controls unavailable".into()),
                },
            )
        }
    };
    Status {
        schema_version: 1,
        device: Device {
            name: "Razer Blade 15 (2023)",
            usb_id: "1532:029E",
            connected,
            access,
        },
        battery_health,
        power,
        display: Capability::from_result(display::internal_display()),
        fans,
        preferences: Capability::from_result(preferences::load()),
        power_source: Capability::from_result(preferences::power_source()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fv_device_labels() {
        use DeviceAccess::*;
        for state in [Ready, PermissionDenied, NotFound, Error] {
            let label = match state {
                Ready => "ready",
                PermissionDenied => "permission_denied",
                NotFound => "not_found",
                Error => "error",
            };
            assert_eq!(serde_json::to_value(state).unwrap(), label);
        }
    }
}
