use crate::error::{Error, Result};
use crate::process;
use serde::{Deserialize, Serialize};
use std::thread;
use std::time::Duration;

const HYPRCTL: &str = "/usr/bin/hyprctl";
const HYPRCTL_TIMEOUT: Duration = Duration::from_secs(2);
const HYPRCTL_OUTPUT_LIMIT: usize = 64 * 1024;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct HyprMonitor {
    name: String,
    description: String,
    width: u32,
    height: u32,
    refresh_rate: f64,
    x: i32,
    y: i32,
    scale: f64,
    #[serde(default)]
    disabled: bool,
    #[serde(default)]
    available_modes: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DisplayState {
    pub name: String,
    pub description: String,
    pub width: u32,
    pub height: u32,
    pub refresh_hz: u32,
    pub available_refresh_hz: Vec<u32>,
}

pub fn internal_display() -> Result<DisplayState> {
    let monitors = monitors()?;
    let monitor = monitors
        .into_iter()
        .find(|monitor| monitor.name.starts_with("eDP-") && !monitor.disabled)
        .ok_or_else(|| Error::Command {
            program: "hyprctl".into(),
            message: "active internal display not found".into(),
        })?;
    Ok(to_state(&monitor))
}

pub fn set_internal_refresh(refresh_hz: u32) -> Result<DisplayState> {
    let monitors = monitors()?;
    let monitor = monitors
        .into_iter()
        .find(|monitor| monitor.name.starts_with("eDP-") && !monitor.disabled)
        .ok_or_else(|| Error::Command {
            program: "hyprctl".into(),
            message: "active internal display not found".into(),
        })?;
    let available = refresh_rates(&monitor);
    if !available.contains(&refresh_hz) {
        return Err(Error::InvalidArgument(format!(
            "internal panel supports refresh rates: {}",
            available
                .iter()
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join(", ")
        )));
    }
    if !monitor
        .name
        .chars()
        .all(|character| character.is_ascii_alphanumeric() || character == '-')
    {
        return Err(Error::InvalidArgument(
            "internal display name contains unsupported characters".into(),
        ));
    }

    let code = format!(
        "hl.monitor({{ output = \"{}\", mode = \"{}x{}@{}\", position = \"{}x{}\", scale = {} }})",
        monitor.name,
        monitor.width,
        monitor.height,
        refresh_hz,
        monitor.x,
        monitor.y,
        trim_float(monitor.scale)
    );
    run_hyprctl(&["eval", &code])?;
    let mut actual = internal_display()?;
    for _ in 0..10 {
        if actual.refresh_hz == refresh_hz {
            return Ok(actual);
        }
        thread::sleep(Duration::from_millis(40));
        actual = internal_display()?;
    }
    Err(Error::Readback {
        expected: format!("{refresh_hz} Hz"),
        actual: format!("{} Hz", actual.refresh_hz),
    })
}

fn monitors() -> Result<Vec<HyprMonitor>> {
    let output = process::run_bounded(
        HYPRCTL,
        &["monitors", "-j"],
        HYPRCTL_TIMEOUT,
        HYPRCTL_OUTPUT_LIMIT,
    )?;
    serde_json::from_slice(&output.stdout).map_err(|source| Error::Json {
        program: HYPRCTL.into(),
        source,
    })
}

fn run_hyprctl(args: &[&str]) -> Result<()> {
    process::run_bounded(HYPRCTL, args, HYPRCTL_TIMEOUT, HYPRCTL_OUTPUT_LIMIT).map(|_| ())
}

fn to_state(monitor: &HyprMonitor) -> DisplayState {
    DisplayState {
        name: monitor.name.clone(),
        description: monitor.description.clone(),
        width: monitor.width,
        height: monitor.height,
        refresh_hz: monitor.refresh_rate.round() as u32,
        available_refresh_hz: refresh_rates(monitor),
    }
}

fn refresh_rates(monitor: &HyprMonitor) -> Vec<u32> {
    let resolution = format!("{}x{}@", monitor.width, monitor.height);
    let mut rates = monitor
        .available_modes
        .iter()
        .filter_map(|mode| mode.strip_prefix(&resolution))
        .filter_map(|rate| rate.strip_suffix("Hz"))
        .filter_map(|rate| rate.parse::<f64>().ok())
        .map(|rate| rate.round() as u32)
        .collect::<Vec<_>>();
    rates.sort_unstable();
    rates.dedup();
    rates
}

fn trim_float(value: f64) -> String {
    let rendered = format!("{value:.3}");
    rendered
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fv_native_rates() {
        let mut monitor = HyprMonitor {
            name: "eDP-2".into(),
            description: "panel".into(),
            width: 2560,
            height: 1440,
            refresh_rate: 240.0,
            x: 0,
            y: 0,
            scale: 1.6,
            disabled: false,
            available_modes: Vec::new(),
        };
        // All ordered lists of up to three entries, including duplicate,
        // non-native, rounded and malformed modes.
        let alphabet = [
            ("2560x1440@240.00Hz", Some(240)),
            ("2560x1440@60.00Hz", Some(60)),
            ("1920x1080@60.00Hz", None),
            ("2560x1080@120Hz", None),
            ("2560x1440@59.94Hz", Some(60)),
            ("2560x1440@119.50Hz", Some(120)),
            ("2560x1440@90", None),
            ("2560x1440@badHz", None),
        ];
        for length in 0..=3 {
            for mut code in 0..alphabet.len().pow(length) {
                monitor.available_modes.clear();
                let mut expected = std::collections::BTreeSet::new();
                for _ in 0..length {
                    let (mode, rate) = alphabet[code % alphabet.len()];
                    code /= alphabet.len();
                    monitor.available_modes.push(mode.into());
                    expected.extend(rate);
                }
                assert_eq!(refresh_rates(&monitor), Vec::from_iter(expected));
            }
        }
    }
}
