use crate::error::{Error, Result};
use rustix::fs::{FlockOperation, Mode, OFlags};
use serde::{Deserialize, Serialize};
use std::fs::{self, File, OpenOptions};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

pub const VENDOR_ID: &str = "1532";
pub const PRODUCT_ID: &str = "029E";
const HID_ID: &str = "HID_ID=0003:00001532:0000029E";
const REPORT_LEN: usize = 91;
const STATUS_SUCCESS: u8 = 0x02;
const STATUS_BUSY: u8 = 0x01;
const RETRIES: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PowerMode {
    Balanced,
    Gaming,
    Creator,
    Silent,
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FanMode {
    Auto,
    Manual,
}

impl FanMode {
    fn from_raw(value: u8) -> Result<Self> {
        match value {
            0 => Ok(Self::Auto),
            1 => Ok(Self::Manual),
            _ => Err(Error::InvalidReport),
        }
    }

    const fn raw(self) -> u8 {
        match self {
            Self::Auto => 0,
            Self::Manual => 1,
        }
    }
}

impl PowerMode {
    pub fn from_raw(value: u8) -> Result<Self> {
        match value {
            0 => Ok(Self::Balanced),
            1 => Ok(Self::Gaming),
            2 => Ok(Self::Creator),
            3 => Ok(Self::Silent),
            4 => Ok(Self::Custom),
            _ => Err(Error::InvalidReport),
        }
    }

    pub fn raw(self) -> u8 {
        match self {
            Self::Balanced => 0,
            Self::Gaming => 1,
            Self::Creator => 2,
            Self::Silent => 3,
            Self::Custom => 4,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct BatteryHealth {
    pub enabled: bool,
    pub threshold: u8,
}

impl BatteryHealth {
    fn decode(raw: u8) -> Self {
        Self {
            enabled: raw & 0x80 != 0,
            threshold: raw & 0x7f,
        }
    }

    fn encode(self) -> u8 {
        self.threshold | if self.enabled { 0x80 } else { 0 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct PowerState {
    pub cpu: PowerMode,
    pub gpu: PowerMode,
    pub cpu_boost: u8,
    pub gpu_boost: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct FanState {
    pub mode: FanMode,
    pub zone_1_setpoint_rpm: u16,
    pub zone_2_setpoint_rpm: u16,
}

#[derive(Debug)]
struct Report([u8; REPORT_LEN]);

impl Report {
    fn new(class: u8, command: u8, args: &[u8]) -> Result<Self> {
        if args.len() > 80 {
            return Err(Error::InvalidArgument(
                "HID payload exceeds 80 bytes".into(),
            ));
        }
        let mut bytes = [0_u8; REPORT_LEN];
        bytes[2] = 0x1f;
        bytes[6] = args.len() as u8;
        bytes[7] = class;
        bytes[8] = command;
        bytes[9..9 + args.len()].copy_from_slice(args);
        bytes[89] = bytes[2..88].iter().fold(0, |crc, byte| crc ^ byte);
        Ok(Self(bytes))
    }

    fn validate_for(&self, request: &Self) -> Result<()> {
        let battery_health_reply = request.0[7] == 0x07 && request.0[8] == 0x92;
        if self.0[7] != request.0[7]
            || (!battery_health_reply && self.0[3..5] != request.0[3..5])
            || (self.0[8] != request.0[8] && self.0[8] != request.0[8] | 0x80)
        {
            return Err(Error::MismatchedResponse {
                expected_class: request.0[7],
                expected_command: request.0[8],
                expected_remaining: u16::from_le_bytes([request.0[3], request.0[4]]),
                actual_class: self.0[7],
                actual_command: self.0[8],
                actual_remaining: u16::from_le_bytes([self.0[3], self.0[4]]),
            });
        }
        if self.0[1] != STATUS_SUCCESS {
            return Err(Error::DeviceStatus {
                class: request.0[7],
                command: request.0[8],
                status: self.0[1],
            });
        }
        Ok(())
    }

    fn arg(&self, index: usize) -> Result<u8> {
        self.0.get(9 + index).copied().ok_or(Error::InvalidReport)
    }
}

pub struct BladeHid {
    device: File,
    _lock: File,
    pub path: PathBuf,
}

impl BladeHid {
    pub fn discover() -> Result<Self> {
        Self::discover_in(Path::new("/sys/class/hidraw"), Path::new("/dev"))
    }

    fn discover_in(sys_root: &Path, dev_root: &Path) -> Result<Self> {
        let mut candidates = matching_hidraw_names(sys_root)?;
        candidates.sort();
        if candidates.is_empty() {
            return Err(Error::DeviceNotFound);
        }

        let mut denied = false;
        let mut last_error = None;
        for name in candidates {
            let path = dev_root.join(name);
            match OpenOptions::new().read(true).write(true).open(&path) {
                Ok(device) => {
                    let lock = acquire_lock()?;
                    return Ok(Self {
                        device,
                        _lock: lock,
                        path,
                    });
                }
                Err(source) if source.kind() == std::io::ErrorKind::PermissionDenied => {
                    denied = true
                }
                Err(source) => last_error = Some(Error::Open { path, source }),
            }
        }
        if denied {
            Err(Error::PermissionDenied)
        } else {
            Err(last_error.unwrap_or(Error::DeviceNotFound))
        }
    }

    pub fn battery_health(&self) -> Result<BatteryHealth> {
        let response = self.transact(Report::new(0x07, 0x92, &[0x00])?)?;
        let raw = response.arg(0)?;
        Ok(BatteryHealth::decode(raw))
    }

    pub fn set_battery_health(&self, enabled: bool, threshold: u8) -> Result<BatteryHealth> {
        validate_threshold(threshold)?;
        let raw = BatteryHealth { enabled, threshold }.encode();
        self.write_battery_health(raw)?;
        let actual = self.battery_health()?;
        if actual.enabled != enabled || actual.threshold != threshold {
            return Err(Error::Readback {
                expected: format!("enabled={enabled}, threshold={threshold}"),
                actual: format!("enabled={}, threshold={}", actual.enabled, actual.threshold),
            });
        }
        Ok(actual)
    }

    /// Re-arm an enabled charge limit after the firmware gets stuck in its
    /// plugged-in, not-charging state below the configured limit.
    pub fn refresh_battery_health(&self) -> Result<BatteryHealth> {
        let current = self.battery_health()?;
        if !current.enabled {
            return Ok(current);
        }

        self.write_battery_health(current.threshold)?;
        // The EC acknowledges the setting before its charging loop observes it.
        // An immediate off/on pair leaves the stopped-charging latch intact.
        thread::sleep(Duration::from_secs(2));
        if let Err(error) = self.write_battery_health(current.threshold | 0x80) {
            let _ = self.write_battery_health(current.threshold | 0x80);
            return Err(error);
        }
        let actual = self.battery_health()?;
        if actual != current {
            return Err(Error::Readback {
                expected: format!(
                    "enabled={}, threshold={}",
                    current.enabled, current.threshold
                ),
                actual: format!("enabled={}, threshold={}", actual.enabled, actual.threshold),
            });
        }
        Ok(actual)
    }

    fn write_battery_health(&self, raw: u8) -> Result<()> {
        self.transact(Report::new(0x07, 0x12, &[raw])?)?;
        Ok(())
    }

    pub fn power_state(&self) -> Result<PowerState> {
        Ok(PowerState {
            cpu: self.power_mode(0x01)?,
            gpu: self.power_mode(0x02)?,
            cpu_boost: self.boost(0x01)?,
            gpu_boost: self.boost(0x02)?,
        })
    }

    pub fn fan_state(&self) -> Result<FanState> {
        let (_, zone_1_mode) = self.power_and_fan_mode(0x01)?;
        let (_, zone_2_mode) = self.power_and_fan_mode(0x02)?;
        if zone_1_mode != zone_2_mode {
            return Err(Error::Readback {
                expected: "matching fan modes across both zones".into(),
                actual: format!("zone 1={zone_1_mode:?}, zone 2={zone_2_mode:?}"),
            });
        }
        Ok(FanState {
            mode: zone_1_mode,
            zone_1_setpoint_rpm: self.fan_setpoint(0x01)?,
            zone_2_setpoint_rpm: self.fan_setpoint(0x02)?,
        })
    }

    pub fn set_power_mode(&self, mode: PowerMode) -> Result<PowerState> {
        if mode == PowerMode::Custom {
            return Err(Error::InvalidArgument(
                "custom mode requires explicit CPU and GPU boost values".into(),
            ));
        }
        let prior_fans = self.fan_state()?;
        self.write_power_modes(mode, mode)?;
        let actual = self.power_state()?;
        if actual.cpu != mode || actual.gpu != mode {
            return Err(Error::Readback {
                expected: format!("cpu={mode:?}, gpu={mode:?}"),
                actual: format!("cpu={:?}, gpu={:?}", actual.cpu, actual.gpu),
            });
        }
        self.confirm_fans_unchanged(prior_fans)?;
        Ok(actual)
    }

    pub fn set_custom(&self, cpu_boost: u8, gpu_boost: u8) -> Result<PowerState> {
        if cpu_boost > 3 || gpu_boost > 2 {
            return Err(Error::InvalidArgument(
                "CPU boost must be 0..3 and GPU boost must be 0..2".into(),
            ));
        }
        let prior_fans = self.fan_state()?;
        self.write_power_modes(PowerMode::Custom, PowerMode::Custom)?;
        self.transact(Report::new(0x0d, 0x07, &[0x00, 0x01, cpu_boost])?)?;
        self.transact(Report::new(0x0d, 0x07, &[0x00, 0x02, gpu_boost])?)?;
        let actual = self.power_state()?;
        if actual.cpu != PowerMode::Custom
            || actual.gpu != PowerMode::Custom
            || actual.cpu_boost != cpu_boost
            || actual.gpu_boost != gpu_boost
        {
            return Err(Error::Readback {
                expected: format!("custom cpu={cpu_boost}, gpu={gpu_boost}"),
                actual: format!(
                    "cpu={:?}/{}, gpu={:?}/{}",
                    actual.cpu, actual.cpu_boost, actual.gpu, actual.gpu_boost
                ),
            });
        }
        self.confirm_fans_unchanged(prior_fans)?;
        Ok(actual)
    }

    fn write_power_modes(&self, cpu: PowerMode, gpu: PowerMode) -> Result<()> {
        for (zone, mode) in [(0x01, cpu), (0x02, gpu)] {
            let (_, fan) = self.power_and_fan_mode(zone)?;
            self.transact(Report::new(
                0x0d,
                0x02,
                &[0x00, zone, mode.raw(), fan.raw()],
            )?)?;
        }
        Ok(())
    }

    fn confirm_fans_unchanged(&self, expected: FanState) -> Result<()> {
        let actual = self.fan_state()?;
        if actual != expected {
            return Err(Error::Readback {
                expected: format!(
                    "fan mode={:?}, setpoints={}/{} RPM",
                    expected.mode, expected.zone_1_setpoint_rpm, expected.zone_2_setpoint_rpm
                ),
                actual: format!(
                    "fan mode={:?}, setpoints={}/{} RPM",
                    actual.mode, actual.zone_1_setpoint_rpm, actual.zone_2_setpoint_rpm
                ),
            });
        }
        Ok(())
    }

    pub fn set_fan_auto(&self) -> Result<FanState> {
        self.set_fan(FanMode::Auto, 0)
    }

    pub fn set_fan_max(&self) -> Result<FanState> {
        const MAX_RPM: u16 = 5000;
        self.set_fan(FanMode::Manual, MAX_RPM)
    }

    fn set_fan(&self, mode: FanMode, rpm: u16) -> Result<FanState> {
        for zone in [0x01, 0x02] {
            let (power, _) = self.power_and_fan_mode(zone)?;
            self.transact(Report::new(
                0x0d,
                0x02,
                &[0x00, zone, power.raw(), mode.raw()],
            )?)?;
            if mode == FanMode::Manual {
                self.transact(Report::new(0x0d, 0x01, &[0x00, zone, (rpm / 100) as u8])?)?;
            }
        }
        let actual = self.fan_state()?;
        let setpoints_match = mode == FanMode::Auto
            || (actual.zone_1_setpoint_rpm == rpm && actual.zone_2_setpoint_rpm == rpm);
        if actual.mode != mode || !setpoints_match {
            return Err(Error::Readback {
                expected: format!("mode={mode:?}, setpoint={rpm} RPM"),
                actual: format!(
                    "mode={:?}, setpoints={}/{} RPM",
                    actual.mode, actual.zone_1_setpoint_rpm, actual.zone_2_setpoint_rpm
                ),
            });
        }
        Ok(actual)
    }

    fn power_mode(&self, zone: u8) -> Result<PowerMode> {
        self.power_and_fan_mode(zone).map(|(power, _)| power)
    }

    fn power_and_fan_mode(&self, zone: u8) -> Result<(PowerMode, FanMode)> {
        let response = self.transact(Report::new(0x0d, 0x82, &[0x00, zone, 0x00, 0x00])?)?;
        Ok((
            PowerMode::from_raw(response.arg(2)?)?,
            FanMode::from_raw(response.arg(3)?)?,
        ))
    }

    fn fan_setpoint(&self, zone: u8) -> Result<u16> {
        let response = self.transact(Report::new(0x0d, 0x81, &[0x00, zone, 0x00])?)?;
        Ok(u16::from(response.arg(2)?) * 100)
    }

    fn boost(&self, zone: u8) -> Result<u8> {
        let response = self.transact(Report::new(0x0d, 0x87, &[0x00, zone, 0x00])?)?;
        response.arg(2)
    }

    fn transact(&self, request: Report) -> Result<Report> {
        let fd = self.device.as_raw_fd();
        for attempt in 0..RETRIES {
            let mut sent = request.0;
            let written = unsafe { libc::ioctl(fd, hid_iowr(0x06, REPORT_LEN), sent.as_mut_ptr()) };
            if written < 0 {
                return Err(Error::Ioctl(std::io::Error::last_os_error()));
            }
            thread::sleep(Duration::from_millis(1));
            let mut received = [0_u8; REPORT_LEN];
            let read =
                unsafe { libc::ioctl(fd, hid_iowr(0x07, REPORT_LEN), received.as_mut_ptr()) };
            if read < 0 {
                return Err(Error::Ioctl(std::io::Error::last_os_error()));
            }
            let response = Report(received);
            if response.0[1] == STATUS_BUSY && attempt + 1 < RETRIES {
                thread::sleep(Duration::from_millis(8));
                continue;
            }
            response.validate_for(&request)?;
            return Ok(response);
        }
        Err(Error::InvalidReport)
    }
}

fn acquire_lock() -> Result<File> {
    let runtime_dir = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
    acquire_lock_in(runtime_dir.as_deref())
}

fn acquire_lock_in(runtime_dir: Option<&Path>) -> Result<File> {
    let runtime_dir = runtime_dir
        .ok_or_else(|| Error::InvalidArgument("XDG_RUNTIME_DIR is unavailable".into()))?;
    if !runtime_dir.is_absolute() {
        return Err(Error::InvalidArgument(
            "XDG_RUNTIME_DIR must be an absolute path".into(),
        ));
    }
    let path = runtime_dir.join("omarchy-razer-blade.lock");
    let directory = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(runtime_dir)
        .map_err(|source| Error::Open {
            path: runtime_dir.to_path_buf(),
            source,
        })?;
    let directory_metadata = directory.metadata().map_err(|source| Error::Open {
        path: runtime_dir.to_path_buf(),
        source,
    })?;
    if !directory_metadata.is_dir()
        || directory_metadata.uid() != current_uid()
        || directory_metadata.mode() & 0o022 != 0
    {
        return Err(Error::InvalidArgument(
            "XDG_RUNTIME_DIR must be an owner-controlled directory".into(),
        ));
    }
    let descriptor = rustix::fs::openat(
        &directory,
        "omarchy-razer-blade.lock",
        OFlags::RDWR | OFlags::CREATE | OFlags::CLOEXEC | OFlags::NOFOLLOW,
        Mode::from_raw_mode(0o600),
    )
    .map_err(|source| Error::Open {
        path: path.clone(),
        source: std::io::Error::from_raw_os_error(source.raw_os_error()),
    })?;
    let lock = File::from(descriptor);
    let metadata = lock.metadata().map_err(|source| Error::Open {
        path: path.clone(),
        source,
    })?;
    if !metadata.is_file()
        || metadata.uid() != current_uid()
        || metadata.nlink() != 1
        || metadata.mode() & 0o022 != 0
    {
        return Err(Error::InvalidArgument(
            "hardware lock must be a single-link, owner-controlled regular file".into(),
        ));
    }
    rustix::fs::flock(&lock, FlockOperation::LockExclusive)
        .map_err(|source| Error::Ioctl(std::io::Error::from_raw_os_error(source.raw_os_error())))?;
    Ok(lock)
}

fn current_uid() -> u32 {
    unsafe { libc::geteuid() }
}

fn matching_hidraw_names(sys_root: &Path) -> Result<Vec<String>> {
    let entries = fs::read_dir(sys_root).map_err(|source| Error::Read {
        path: sys_root.to_path_buf(),
        source,
    })?;
    let mut names = Vec::new();
    for entry in entries.flatten() {
        let uevent = entry.path().join("device/uevent");
        let Ok(text) = fs::read_to_string(&uevent) else {
            continue;
        };
        if text.lines().any(|line| line == HID_ID) {
            names.push(entry.file_name().to_string_lossy().into_owned());
        }
    }
    Ok(names)
}

fn validate_threshold(threshold: u8) -> Result<()> {
    if (50..=80).contains(&threshold) && threshold.is_multiple_of(5) {
        Ok(())
    } else {
        Err(Error::InvalidArgument(
            "charge threshold must be 50..80 in 5% steps".into(),
        ))
    }
}

const fn hid_iowr(number: u64, size: usize) -> libc::c_ulong {
    const IOC_NRBITS: u64 = 8;
    const IOC_TYPEBITS: u64 = 8;
    const IOC_SIZEBITS: u64 = 14;
    const IOC_NRSHIFT: u64 = 0;
    const IOC_TYPESHIFT: u64 = IOC_NRSHIFT + IOC_NRBITS;
    const IOC_SIZESHIFT: u64 = IOC_TYPESHIFT + IOC_TYPEBITS;
    const IOC_DIRSHIFT: u64 = IOC_SIZESHIFT + IOC_SIZEBITS;
    const IOC_READ: u64 = 2;
    const IOC_WRITE: u64 = 1;
    (((IOC_READ | IOC_WRITE) << IOC_DIRSHIFT)
        | ((b'H' as u64) << IOC_TYPESHIFT)
        | (number << IOC_NRSHIFT)
        | ((size as u64) << IOC_SIZESHIFT)) as libc::c_ulong
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use tempfile::tempdir;

    #[test]
    fn fv_report_layout() {
        // In-memory format only. Exhaust the one-byte payload and every
        // length through the first rejected size with each repeated byte.
        for byte in 0..=u8::MAX {
            for size in 0..=81 {
                let result = Report::new(0x07, 0x92, &vec![byte; size]);
                if size > 80 {
                    assert!(result.is_err());
                    continue;
                }
                let report = result.unwrap();
                let mut expected = [0_u8; 91];
                expected[2] = 0x1f;
                expected[6..9].copy_from_slice(&[size as u8, 7, 0x92]);
                expected[9..9 + size].fill(byte);
                let odd = size.min(79) % 2 == 1;
                expected[89] = 0x1f ^ size as u8 ^ 7 ^ 0x92 ^ if odd { byte } else { 0 };
                assert_eq!(report.0, expected);
            }
        }
    }

    #[test]
    fn fv_charge_settings() {
        for raw in 0..=u8::MAX {
            let health = BatteryHealth::decode(raw);
            assert_eq!(health.enabled, raw >= 128);
            assert_eq!(health.threshold, raw % 128);
            assert_eq!(health.encode(), raw);
            assert_eq!(
                validate_threshold(raw).is_ok(),
                (0..7).any(|i| raw == 50 + i * 5)
            );
        }
    }

    #[test]
    fn matching_device_without_access_reports_permission_denied() {
        let sys = tempdir().unwrap();
        let dev = tempdir().unwrap();
        let device = sys.path().join("hidraw0/device");
        fs::create_dir_all(&device).unwrap();
        fs::write(device.join("uevent"), format!("{HID_ID}\n")).unwrap();

        let hidraw = dev.path().join("hidraw0");
        fs::write(&hidraw, []).unwrap();
        fs::set_permissions(&hidraw, fs::Permissions::from_mode(0o000)).unwrap();

        assert!(matches!(
            BladeHid::discover_in(sys.path(), dev.path()),
            Err(Error::PermissionDenied)
        ));
    }

    #[test]
    fn hardware_lock_requires_a_private_runtime_directory() {
        assert!(acquire_lock_in(None).is_err());

        let directory = tempdir().unwrap();
        fs::set_permissions(directory.path(), fs::Permissions::from_mode(0o777)).unwrap();
        assert!(acquire_lock_in(Some(directory.path())).is_err());
    }

    #[test]
    fn hardware_lock_rejects_symlink_targets() {
        use std::os::unix::fs::symlink;

        let directory = tempdir().unwrap();
        let target = directory.path().join("target");
        fs::write(&target, []).unwrap();
        symlink(&target, directory.path().join("omarchy-razer-blade.lock")).unwrap();
        assert!(acquire_lock_in(Some(directory.path())).is_err());
    }
}
