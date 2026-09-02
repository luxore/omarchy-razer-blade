use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Razer Blade 15 (2023) HID interface was not found")]
    DeviceNotFound,
    #[error("Razer Blade controls need device access; reinstall the omarchy-razer-blade package")]
    PermissionDenied,
    #[error("unable to open {path}: {source}")]
    Open {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("HID feature-report transaction failed: {0}")]
    Ioctl(std::io::Error),
    #[error(
        "Razer response did not match request: expected class/command/remaining {expected_class:#04x}/{expected_command:#04x}/{expected_remaining:#06x}, got {actual_class:#04x}/{actual_command:#04x}/{actual_remaining:#06x}"
    )]
    MismatchedResponse {
        expected_class: u8,
        expected_command: u8,
        expected_remaining: u16,
        actual_class: u8,
        actual_command: u8,
        actual_remaining: u16,
    },
    #[error("Razer command {class:#04x}/{command:#04x} returned status {status:#04x}")]
    DeviceStatus { class: u8, command: u8, status: u8 },
    #[error("invalid Razer feature report")]
    InvalidReport,
    #[error("{0}")]
    InvalidArgument(String),
    #[error("command {program} failed: {message}")]
    Command { program: String, message: String },
    #[error("invalid JSON from {program}: {source}")]
    Json {
        program: String,
        source: serde_json::Error,
    },
    #[error("unable to read {path}: {source}")]
    Read {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("unable to write {path}: {source}")]
    Write {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("requested value was not confirmed by readback: expected {expected}, got {actual}")]
    Readback { expected: String, actual: String },
}

pub type Result<T> = std::result::Result<T, Error>;
