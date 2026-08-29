use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use std::process::Command;
use std::thread;
use std::time::Duration;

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
    let output = Command::new("hyprctl")
        .args(["monitors", "-j"])
        .output()
        .map_err(|source| Error::Command {
            program: "hyprctl".into(),
            message: source.to_string(),
        })?;
    if !output.status.success() {
        return Err(Error::Command {
            program: "hyprctl".into(),
            message: String::from_utf8_lossy(&output.stderr).trim().into(),
        });
    }
    serde_json::from_slice(&output.stdout).map_err(|source| Error::Json {
        program: "hyprctl".into(),
        source,
    })
}

fn run_hyprctl(args: &[&str]) -> Result<()> {
    let output = Command::new("hyprctl")
        .args(args)
        .output()
        .map_err(|source| Error::Command {
            program: "hyprctl".into(),
            message: source.to_string(),
        })?;
    if output.status.success() {
        Ok(())
    } else {
        Err(Error::Command {
            program: "hyprctl".into(),
            message: String::from_utf8_lossy(&output.stderr).trim().into(),
        })
    }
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
    fn refresh_rates_are_filtered_to_native_resolution() {
        let monitor = HyprMonitor {
            name: "eDP-2".into(),
            description: "panel".into(),
            width: 2560,
            height: 1440,
            refresh_rate: 240.0,
            x: 0,
            y: 0,
            scale: 1.6,
            disabled: false,
            available_modes: vec![
                "2560x1440@240.00Hz".into(),
                "2560x1440@60.00Hz".into(),
                "1920x1080@60.00Hz".into(),
            ],
        };
        assert_eq!(refresh_rates(&monitor), vec![60, 240]);
    }
}
