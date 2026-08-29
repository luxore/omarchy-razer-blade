use crate::display::{self, DisplayState};
use crate::error::{Error, Result};
use crate::hid::{BladeHid, PowerMode, PowerState};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

const SCHEMA_VERSION: u8 = 1;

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

    let power = if preferences.power.enabled {
        let target = preferences.power_target(source);
        let device = BladeHid::discover()?;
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
        display,
        power,
    })
}

fn preferences_path() -> Result<PathBuf> {
    if let Some(path) = std::env::var_os("XDG_CONFIG_HOME") {
        return Ok(PathBuf::from(path)
            .join("omarchy-razer-blade")
            .join("preferences.json"));
    }
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .map(|home| {
            home.join(".config")
                .join("omarchy-razer-blade")
                .join("preferences.json")
        })
        .ok_or_else(|| Error::InvalidArgument("HOME and XDG_CONFIG_HOME are unavailable".into()))
}

fn load_from(path: &Path) -> Result<Preferences> {
    if !path.exists() {
        return Ok(Preferences::default());
    }
    let bytes = fs::read(path).map_err(|source| Error::Read {
        path: path.to_path_buf(),
        source,
    })?;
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
    let parent = path.parent().ok_or_else(|| {
        Error::InvalidArgument("preferences path does not have a parent directory".into())
    })?;
    fs::create_dir_all(parent).map_err(|source| Error::Write {
        path: parent.to_path_buf(),
        source,
    })?;
    let temporary = path.with_extension("json.tmp");
    let bytes = serde_json::to_vec_pretty(preferences).expect("known preferences serialize");
    fs::write(&temporary, bytes).map_err(|source| Error::Write {
        path: temporary.clone(),
        source,
    })?;
    fs::rename(&temporary, path).map_err(|source| Error::Write {
        path: path.to_path_buf(),
        source,
    })
}

fn power_source_from(root: &Path) -> Result<PowerSource> {
    let entries = fs::read_dir(root).map_err(|source| Error::Read {
        path: root.to_path_buf(),
        source,
    })?;
    let mut found_mains = false;
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(kind) = fs::read_to_string(path.join("type")) else {
            continue;
        };
        if kind.trim() != "Mains" {
            continue;
        }
        found_mains = true;
        let online_path = path.join("online");
        let online = fs::read_to_string(&online_path).map_err(|source| Error::Read {
            path: online_path,
            source,
        })?;
        if online.trim() == "1" {
            return Ok(PowerSource::Ac);
        }
    }
    if found_mains {
        Ok(PowerSource::Battery)
    } else {
        Err(Error::InvalidArgument(
            "no mains power supply was found in sysfs".into(),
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
    fn invalid_preferences_fail_instead_of_falling_back() {
        let directory = tempdir().unwrap();
        let path = directory.path().join("preferences.json");
        fs::write(&path, r#"{"schema_version":99}"#).unwrap();
        assert!(load_from(&path).is_err());
    }

    #[test]
    fn both_power_aware_refresh_targets_must_exist() {
        assert!(validate_refresh_targets(240, 60, &[60, 240]).is_ok());
        assert!(validate_refresh_targets(240, 120, &[60, 240]).is_err());
    }
}
