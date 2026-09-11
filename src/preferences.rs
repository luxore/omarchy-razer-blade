use crate::display::{self, DisplayState};
use crate::error::{Error, Result};
use crate::hid::{BladeHid, PowerMode, PowerState};
use rustix::fs::{AtFlags, Mode, OFlags};
use rustix::rand::GetRandomFlags;
use serde::{Deserialize, Serialize};
use std::ffi::OsStr;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

const SCHEMA_VERSION: u8 = 1;
const MAX_PREFERENCES_BYTES: usize = 16 * 1024;
const CHARGE_GAUGE_TOLERANCE_PERCENT: u8 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PowerSource {
    Ac,
    Battery,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct PowerAware<T> {
    pub enabled: bool,
    pub ac: T,
    pub battery: T,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default)]
pub struct Preferences {
    pub schema_version: u8,
    pub display: PowerAware<u32>,
    pub power: PowerAware<PowerMode>,
}

#[derive(Debug, Serialize)]
pub struct Applied<T: Serialize> {
    pub enabled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub changed: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<T>,
}

#[derive(Debug, Serialize)]
pub struct ReconcileResult {
    pub power_source: PowerSource,
    pub charge: Applied<crate::hid::BatteryHealth>,
    pub display: Applied<DisplayState>,
    pub power: Applied<PowerState>,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            display: PowerAware {
                enabled: false,
                ac: 240,
                battery: 60,
            },
            power: PowerAware {
                enabled: false,
                ac: PowerMode::Balanced,
                battery: PowerMode::Silent,
            },
        }
    }
}

impl Preferences {
    pub fn validate(&self) -> Result<()> {
        if self.schema_version != SCHEMA_VERSION {
            return Err(Error::InvalidArgument(format!(
                "unsupported preferences schema {}",
                self.schema_version
            )));
        }
        if self.display.ac == 0 || self.display.battery == 0 {
            return Err(Error::InvalidArgument(
                "display refresh preferences must be greater than zero".into(),
            ));
        }
        if [self.power.ac, self.power.battery].contains(&PowerMode::Custom) {
            return Err(Error::InvalidArgument(
                "power-aware custom mode requires explicit boost values and is not supported"
                    .into(),
            ));
        }
        Ok(())
    }

    pub fn display_target(&self, source: PowerSource) -> u32 {
        match source {
            PowerSource::Ac => self.display.ac,
            PowerSource::Battery => self.display.battery,
        }
    }

    pub fn power_target(&self, source: PowerSource) -> PowerMode {
        match source {
            PowerSource::Ac => self.power.ac,
            PowerSource::Battery => self.power.battery,
        }
    }
}

pub fn load() -> Result<Preferences> {
    load_from(&preferences_path()?)
}

pub fn save(preferences: &Preferences) -> Result<()> {
    save_to(&preferences_path()?, preferences)
}

pub fn validate_display_targets(preferences: &Preferences) -> Result<()> {
    let display = display::internal_display()?;
    validate_refresh_targets(
        preferences.display.ac,
        preferences.display.battery,
        &display.available_refresh_hz,
    )
}

pub fn power_source() -> Result<PowerSource> {
    power_source_from(Path::new("/sys/class/power_supply"))
}

pub fn reconcile() -> Result<ReconcileResult> {
    let preferences = load()?;
    let source = power_source()?;

    let device = BladeHid::discover()?;
    let current_charge = device.battery_health()?;
    let refresh_charge = should_refresh_charge(source, current_charge, battery_reading().as_ref());
    let charge_value = if refresh_charge {
        let restored = device.refresh_battery_health()?;
        verify_charge_recovery(restored.threshold)?;
        restored
    } else {
        current_charge
    };
    let charge = Applied {
        enabled: charge_value.enabled,
        changed: Some(refresh_charge),
        value: Some(charge_value),
    };

    let power = if preferences.power.enabled {
        let target = preferences.power_target(source);
        let current = device.power_state()?;
        let changed = current.cpu != target || current.gpu != target;
        let value = if changed {
            device.set_power_mode(target)?
        } else {
            current
        };
        Applied {
            enabled: true,
            changed: Some(changed),
            value: Some(value),
        }
    } else {
        Applied {
            enabled: false,
            changed: None,
            value: None,
        }
    };

    let display = if preferences.display.enabled {
        let target = preferences.display_target(source);
        let current = display::internal_display()?;
        let changed = current.refresh_hz != target;
        let value = if changed {
            display::set_internal_refresh(target)?
        } else {
            current
        };
        Applied {
            enabled: true,
            changed: Some(changed),
            value: Some(value),
        }
    } else {
        Applied {
            enabled: false,
            changed: None,
            value: None,
        }
    };

    Ok(ReconcileResult {
        power_source: source,
        charge,
        display,
        power,
    })
}

#[derive(Debug)]
struct BatteryReading {
    capacity: u8,
    status: String,
}

fn battery_reading() -> Option<BatteryReading> {
    battery_reading_from(Path::new("/sys/class/power_supply"))
}

fn battery_reading_from(root: &Path) -> Option<BatteryReading> {
    let entries = fs::read_dir(root).ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name();
        if !name.to_string_lossy().starts_with("BAT") {
            continue;
        }
        let Ok(value) = fs::read_to_string(entry.path().join("capacity")) else {
            continue;
        };
        let Ok(status) = fs::read_to_string(entry.path().join("status")) else {
            continue;
        };
        if let Ok(capacity @ 0..=100) = value.trim().parse::<u8>() {
            return Some(BatteryReading {
                capacity,
                status: status.trim().to_owned(),
            });
        }
    }
    None
}

fn should_refresh_charge(
    source: PowerSource,
    charge: crate::hid::BatteryHealth,
    battery: Option<&BatteryReading>,
) -> bool {
    source == PowerSource::Ac
        && charge.enabled
        && battery.is_some_and(|value| {
            matches!(value.status.as_str(), "Not charging" | "Discharging")
                && value
                    .capacity
                    .saturating_add(CHARGE_GAUGE_TOLERANCE_PERCENT)
                    < charge.threshold
        })
}

fn charge_recovered(battery: &BatteryReading, threshold: u8) -> bool {
    battery.status == "Charging"
        || battery
            .capacity
            .saturating_add(CHARGE_GAUGE_TOLERANCE_PERCENT)
            >= threshold
}

fn verify_charge_recovery(threshold: u8) -> Result<()> {
    // ACPI battery readings can lag the EC. Check the real charging state only
    // after restoring the limiter, and bound the wait inside the panel deadline.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    loop {
        let battery = battery_reading();
        if battery
            .as_ref()
            .is_some_and(|value| charge_recovered(value, threshold))
        {
            return Ok(());
        }
        if std::time::Instant::now() >= deadline {
            return Err(Error::Readback {
                expected: format!(
                    "battery charging toward {threshold}% after restoring charge limit"
                ),
                actual: battery.map_or_else(
                    || "battery reading unavailable".into(),
                    |value| format!("{} at {}%", value.status, value.capacity),
                ),
            });
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
}

fn preferences_path() -> Result<PathBuf> {
    if let Some(path) = std::env::var_os("XDG_CONFIG_HOME") {
        let path = PathBuf::from(path);
        if !path.is_absolute() {
            return Err(Error::InvalidArgument(
                "XDG_CONFIG_HOME must be an absolute path".into(),
            ));
        }
        return Ok(path.join("omarchy-razer-blade").join("preferences.json"));
    }
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .map(|home| {
            if !home.is_absolute() {
                return Err(Error::InvalidArgument(
                    "HOME must be an absolute path".into(),
                ));
            }
            Ok(home
                .join(".config")
                .join("omarchy-razer-blade")
                .join("preferences.json"))
        })
        .transpose()?
        .ok_or_else(|| Error::InvalidArgument("HOME and XDG_CONFIG_HOME are unavailable".into()))
}

fn load_from(path: &Path) -> Result<Preferences> {
    let (directory, name) = match open_parent(path, false) {
        Ok(parent) => parent,
        Err(Error::Read { source, .. }) if source.kind() == std::io::ErrorKind::NotFound => {
            return Ok(Preferences::default());
        }
        Err(error) => return Err(error),
    };
    let descriptor = match rustix::fs::openat(
        &directory,
        name,
        OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW,
        Mode::empty(),
    ) {
        Ok(descriptor) => descriptor,
        Err(rustix::io::Errno::NOENT) => return Ok(Preferences::default()),
        Err(source) => {
            return Err(Error::Read {
                path: path.to_path_buf(),
                source: io_error(source),
            });
        }
    };
    let mut file = File::from(descriptor);
    validate_regular_file(path, &file, MAX_PREFERENCES_BYTES)?;
    let mut bytes = Vec::with_capacity(MAX_PREFERENCES_BYTES.min(4096));
    Read::by_ref(&mut file)
        .take((MAX_PREFERENCES_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|source| Error::Read {
            path: path.to_path_buf(),
            source,
        })?;
    if bytes.len() > MAX_PREFERENCES_BYTES {
        return Err(Error::InvalidArgument(format!(
            "preferences file exceeds {MAX_PREFERENCES_BYTES} bytes"
        )));
    }
    let preferences: Preferences =
        serde_json::from_slice(&bytes).map_err(|source| Error::Json {
            program: path.display().to_string(),
            source,
        })?;
    preferences.validate()?;
    Ok(preferences)
}

fn save_to(path: &Path, preferences: &Preferences) -> Result<()> {
    preferences.validate()?;
    let bytes = serde_json::to_vec_pretty(preferences).expect("known preferences serialize");
    if bytes.len() > MAX_PREFERENCES_BYTES {
        return Err(Error::InvalidArgument(format!(
            "preferences document exceeds {MAX_PREFERENCES_BYTES} bytes"
        )));
    }
    let (directory, name) = open_parent(path, true)?;
    validate_existing_target(path, &directory, name)?;
    let (temporary_name, mut temporary) = create_temporary(&directory, name)?;
    let result = (|| {
        temporary.write_all(&bytes).map_err(|source| Error::Write {
            path: path.to_path_buf(),
            source,
        })?;
        temporary.sync_all().map_err(|source| Error::Write {
            path: path.to_path_buf(),
            source,
        })?;
        rustix::fs::renameat(&directory, temporary_name.as_str(), &directory, name).map_err(
            |source| Error::Write {
                path: path.to_path_buf(),
                source: io_error(source),
            },
        )?;
        directory.sync_all().map_err(|source| Error::Write {
            path: path.to_path_buf(),
            source,
        })
    })();
    if result.is_err() {
        let _ = rustix::fs::unlinkat(&directory, temporary_name.as_str(), AtFlags::empty());
    }
    result
}

fn open_parent(path: &Path, create: bool) -> Result<(File, &OsStr)> {
    let parent = path.parent().ok_or_else(|| {
        Error::InvalidArgument("preferences path does not have a parent directory".into())
    })?;
    let name = path.file_name().ok_or_else(|| {
        Error::InvalidArgument("preferences path does not have a file name".into())
    })?;
    if create {
        fs::create_dir_all(parent).map_err(|source| Error::Write {
            path: parent.to_path_buf(),
            source,
        })?;
    }
    let directory = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(parent)
        .map_err(|source| Error::Read {
            path: parent.to_path_buf(),
            source,
        })?;
    let metadata = directory.metadata().map_err(|source| Error::Read {
        path: parent.to_path_buf(),
        source,
    })?;
    if !metadata.is_dir() || metadata.uid() != current_uid() || metadata.mode() & 0o022 != 0 {
        return Err(Error::InvalidArgument(format!(
            "preferences directory {} must be an owner-controlled directory",
            parent.display()
        )));
    }
    Ok((directory, name))
}

fn validate_existing_target(path: &Path, directory: &File, name: &OsStr) -> Result<()> {
    match rustix::fs::openat(
        directory,
        name,
        OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW,
        Mode::empty(),
    ) {
        Ok(descriptor) => {
            validate_regular_file(path, &File::from(descriptor), MAX_PREFERENCES_BYTES)
        }
        Err(rustix::io::Errno::NOENT) => Ok(()),
        Err(source) => Err(Error::Write {
            path: path.to_path_buf(),
            source: io_error(source),
        }),
    }
}

fn validate_regular_file(path: &Path, file: &File, maximum_size: usize) -> Result<()> {
    let metadata = file.metadata().map_err(|source| Error::Read {
        path: path.to_path_buf(),
        source,
    })?;
    if !metadata.is_file()
        || metadata.uid() != current_uid()
        || metadata.nlink() != 1
        || metadata.mode() & 0o022 != 0
    {
        return Err(Error::InvalidArgument(format!(
            "{} must be a single-link, owner-controlled regular file",
            path.display()
        )));
    }
    if metadata.len() > maximum_size as u64 {
        return Err(Error::InvalidArgument(format!(
            "{} exceeds {maximum_size} bytes",
            path.display()
        )));
    }
    Ok(())
}

fn create_temporary(directory: &File, target: &OsStr) -> Result<(String, File)> {
    let target = target.to_string_lossy();
    for _ in 0..8 {
        let mut random = [0_u8; 16];
        rustix::rand::getrandom(&mut random, GetRandomFlags::empty()).map_err(|source| {
            Error::Write {
                path: PathBuf::from(&*target),
                source: io_error(source),
            }
        })?;
        let suffix = random
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        let name = format!(".{target}.{suffix}.tmp");
        match rustix::fs::openat(
            directory,
            name.as_str(),
            OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::CLOEXEC | OFlags::NOFOLLOW,
            Mode::from_raw_mode(0o600),
        ) {
            Ok(descriptor) => return Ok((name, File::from(descriptor))),
            Err(rustix::io::Errno::EXIST) => continue,
            Err(source) => {
                return Err(Error::Write {
                    path: PathBuf::from(&*target),
                    source: io_error(source),
                });
            }
        }
    }
    Err(Error::InvalidArgument(
        "unable to allocate a unique preferences temporary file".into(),
    ))
}

fn current_uid() -> u32 {
    unsafe { libc::geteuid() }
}

fn io_error(source: rustix::io::Errno) -> std::io::Error {
    std::io::Error::from_raw_os_error(source.raw_os_error())
}

fn power_source_from(root: &Path) -> Result<PowerSource> {
    let entries = fs::read_dir(root).map_err(|source| Error::Read {
        path: root.to_path_buf(),
        source,
    })?;
    let mut found_supply = false;
    let mut source_error = None;
    for entry in entries {
        let entry = entry.map_err(|source| Error::Read {
            path: root.to_path_buf(),
            source,
        })?;
        let path = entry.path();
        let Ok(kind) = fs::read_to_string(path.join("type")) else {
            continue;
        };
        // USB-C/PD adapters may have their own supply alongside an offline AC0.
        let kind = kind.trim();
        if kind != "Mains" && kind != "USB" && !kind.starts_with("USB_") {
            continue;
        }
        // A peripheral's supply must not select this laptop's AC profile.
        if fs::read_to_string(path.join("scope")).is_ok_and(|scope| scope.trim() == "Device") {
            continue;
        }
        found_supply = true;
        let online_path = path.join("online");
        match fs::read_to_string(&online_path) {
            Ok(online) => match online.trim() {
                // The kernel also uses 2 for an online programmable supply.
                "1" | "2" => return Ok(PowerSource::Ac),
                "0" => (),
                _ => {
                    source_error = Some(Error::InvalidArgument(
                        "invalid external power supply online state".into(),
                    ));
                }
            },
            Err(source) => {
                source_error = Some(Error::Read {
                    path: online_path,
                    source,
                });
            }
        }
    }
    if let Some(error) = source_error {
        Err(error)
    } else if found_supply {
        Ok(PowerSource::Battery)
    } else {
        Err(Error::InvalidArgument(
            "no external power supply was found in sysfs".into(),
        ))
    }
}

fn validate_refresh_targets(ac: u32, battery: u32, available: &[u32]) -> Result<()> {
    if available.contains(&ac) && available.contains(&battery) {
        Ok(())
    } else {
        Err(Error::InvalidArgument(format!(
            "internal panel supports refresh rates: {}",
            available
                .iter()
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join(", ")
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};
    use tempfile::tempdir;

    #[test]
    fn defaults_are_opt_in_and_match_the_blade_panel() {
        let preferences = Preferences::default();
        assert!(!preferences.display.enabled);
        assert!(!preferences.power.enabled);
        assert_eq!(preferences.display_target(PowerSource::Ac), 240);
        assert_eq!(preferences.display_target(PowerSource::Battery), 60);
        assert_eq!(
            preferences.power_target(PowerSource::Battery),
            PowerMode::Silent
        );
    }

    #[test]
    fn preferences_round_trip_through_the_canonical_file() {
        let directory = tempdir().unwrap();
        let path = directory.path().join("nested/preferences.json");
        let mut preferences = Preferences::default();
        preferences.display.enabled = true;
        save_to(&path, &preferences).unwrap();
        assert_eq!(load_from(&path).unwrap(), preferences);
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }

    #[test]
    fn power_source_uses_the_live_mains_online_state() {
        let directory = tempdir().unwrap();
        let ac = directory.path().join("AC0");
        fs::create_dir(&ac).unwrap();
        fs::write(ac.join("type"), "Mains\n").unwrap();
        fs::write(ac.join("online"), "0\n").unwrap();
        assert_eq!(
            power_source_from(directory.path()).unwrap(),
            PowerSource::Battery
        );
        fs::write(ac.join("online"), "1\n").unwrap();
        assert_eq!(
            power_source_from(directory.path()).unwrap(),
            PowerSource::Ac
        );
    }

    #[test]
    fn charge_refresh_only_repairs_an_enabled_limit_below_capacity_target() {
        let charge = crate::hid::BatteryHealth {
            enabled: true,
            threshold: 80,
        };
        let stalled = BatteryReading {
            capacity: 74,
            status: "Not charging".into(),
        };
        assert!(should_refresh_charge(
            PowerSource::Ac,
            charge,
            Some(&stalled)
        ));
        for capacity in [79, 80, 100] {
            let battery = BatteryReading {
                capacity,
                status: "Not charging".into(),
            };
            assert!(!should_refresh_charge(
                PowerSource::Ac,
                charge,
                Some(&battery)
            ));
        }
        let draining = BatteryReading {
            capacity: 74,
            status: "Discharging".into(),
        };
        assert!(should_refresh_charge(
            PowerSource::Ac,
            charge,
            Some(&draining)
        ));
        assert!(!should_refresh_charge(
            PowerSource::Battery,
            charge,
            Some(&draining)
        ));
        for status in ["Charging", "Full", "Unknown"] {
            let battery = BatteryReading {
                capacity: 74,
                status: status.into(),
            };
            assert!(!should_refresh_charge(
                PowerSource::Ac,
                charge,
                Some(&battery)
            ));
        }
        assert!(!should_refresh_charge(
            PowerSource::Battery,
            charge,
            Some(&stalled)
        ));
        assert!(!should_refresh_charge(
            PowerSource::Ac,
            crate::hid::BatteryHealth {
                enabled: false,
                threshold: 80,
            },
            Some(&stalled),
        ));
        assert!(!should_refresh_charge(PowerSource::Ac, charge, None));
    }

    #[test]
    fn charge_recovery_requires_charging_or_reaching_the_limit() {
        assert!(!charge_recovered(
            &BatteryReading {
                capacity: 74,
                status: "Not charging".into()
            },
            80
        ));
        assert!(!charge_recovered(
            &BatteryReading {
                capacity: 74,
                status: "Unknown".into()
            },
            80
        ));
        assert!(charge_recovered(
            &BatteryReading {
                capacity: 74,
                status: "Charging".into()
            },
            80
        ));
        assert!(charge_recovered(
            &BatteryReading {
                capacity: 79,
                status: "Not charging".into()
            },
            80
        ));
    }

    #[test]
    fn battery_reading_requires_valid_capacity_and_status() {
        let directory = tempdir().unwrap();
        let battery = directory.path().join("BAT0");
        fs::create_dir(&battery).unwrap();
        fs::write(battery.join("capacity"), "74\n").unwrap();
        assert!(battery_reading_from(directory.path()).is_none());
        fs::write(battery.join("status"), "Not charging\n").unwrap();
        let reading = battery_reading_from(directory.path()).unwrap();
        assert_eq!(reading.capacity, 74);
        assert_eq!(reading.status, "Not charging");
        for invalid in ["101", "255", "invalid"] {
            fs::write(battery.join("capacity"), invalid).unwrap();
            assert!(battery_reading_from(directory.path()).is_none());
        }
    }

    #[test]
    fn usb_power_overrides_offline_mains_and_ignores_peripherals() {
        let directory = tempdir().unwrap();
        let ac = directory.path().join("AC0");
        let usb = directory.path().join("ucsi-source");
        fs::create_dir(&ac).unwrap();
        fs::create_dir(&usb).unwrap();
        fs::write(ac.join("type"), "Mains\n").unwrap();
        fs::write(ac.join("online"), "0\n").unwrap();
        for kind in ["USB", "USB_C", "USB_PD", "USB_PD_DRP"] {
            fs::write(usb.join("type"), kind).unwrap();
            for online in ["1", "2"] {
                fs::write(usb.join("online"), online).unwrap();
                assert_eq!(
                    power_source_from(directory.path()).unwrap(),
                    PowerSource::Ac
                );
            }
        }
        fs::write(usb.join("scope"), "Device\n").unwrap();
        assert_eq!(
            power_source_from(directory.path()).unwrap(),
            PowerSource::Battery
        );
        fs::write(usb.join("scope"), "System\n").unwrap();
        fs::write(usb.join("online"), "0\n").unwrap();
        assert_eq!(
            power_source_from(directory.path()).unwrap(),
            PowerSource::Battery
        );
    }

    #[test]
    fn unknown_supply_state_never_silently_selects_battery() {
        let directory = tempdir().unwrap();
        let usb = directory.path().join("USB0");
        fs::create_dir(&usb).unwrap();
        fs::write(usb.join("type"), "USB_PD\n").unwrap();
        assert!(power_source_from(directory.path()).is_err());
        fs::write(usb.join("online"), "invalid\n").unwrap();
        assert!(power_source_from(directory.path()).is_err());
        let ac = directory.path().join("AC0");
        fs::create_dir(&ac).unwrap();
        fs::write(ac.join("type"), "Mains\n").unwrap();
        fs::write(ac.join("online"), "1\n").unwrap();
        assert_eq!(
            power_source_from(directory.path()).unwrap(),
            PowerSource::Ac
        );
    }

    #[test]
    fn invalid_preferences_fail_instead_of_falling_back() {
        let directory = tempdir().unwrap();
        let path = directory.path().join("preferences.json");
        fs::write(&path, r#"{"schema_version":99}"#).unwrap();
        assert!(load_from(&path).is_err());
    }

    #[test]
    fn missing_preferences_directory_uses_defaults() {
        let directory = tempdir().unwrap();
        let path = directory.path().join("missing/preferences.json");
        assert_eq!(load_from(&path).unwrap(), Preferences::default());
    }

    #[test]
    fn preferences_reject_symlinks_hardlinks_and_oversized_files() {
        let directory = tempdir().unwrap();
        let source = directory.path().join("source.json");
        fs::write(&source, b"{}").unwrap();

        let symlink_path = directory.path().join("symlink.json");
        symlink(&source, &symlink_path).unwrap();
        assert!(load_from(&symlink_path).is_err());

        let hardlink_path = directory.path().join("hardlink.json");
        fs::hard_link(&source, &hardlink_path).unwrap();
        assert!(load_from(&hardlink_path).is_err());

        let oversized_path = directory.path().join("oversized.json");
        fs::write(&oversized_path, vec![b' '; MAX_PREFERENCES_BYTES + 1]).unwrap();
        assert!(load_from(&oversized_path).is_err());
    }

    #[test]
    fn both_power_aware_refresh_targets_must_exist() {
        assert!(validate_refresh_targets(240, 60, &[60, 240]).is_ok());
        assert!(validate_refresh_targets(240, 120, &[60, 240]).is_err());
    }
}
