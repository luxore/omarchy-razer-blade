use clap::{Parser, Subcommand, ValueEnum};
use omarchy_razer_blade::display;
use omarchy_razer_blade::error::Result;
use omarchy_razer_blade::hid::{BladeHid, PowerMode};
use omarchy_razer_blade::preferences;
use omarchy_razer_blade::status;
use serde::Serialize;

const MAX_STDOUT_BYTES: usize = 64 * 1024;
const MAX_STDERR_BYTES: usize = 4 * 1024;

#[derive(Debug, Parser)]
#[command(name = "omarchy-razer-blade", version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Return every supported capability in one stable JSON document.
    Status,
    /// Change a Blade setting and verify it by immediate readback.
    Set {
        #[command(subcommand)]
        setting: Setting,
    },
    /// Read or change power-aware preferences.
    Preferences {
        #[command(subcommand)]
        action: PreferencesAction,
    },
    /// Apply enabled preferences for the live AC or battery state.
    Reconcile,
}

#[derive(Debug, Subcommand)]
enum PreferencesAction {
    /// Return the canonical preferences document.
    Show,
    /// Configure automatic internal-display refresh switching.
    Display {
        #[arg(long)]
        enabled: OnOff,
        #[arg(long)]
        ac: u32,
        #[arg(long)]
        battery: u32,
    },
    /// Configure automatic Blade firmware profile switching.
    Power {
        #[arg(long)]
        enabled: OnOff,
        #[arg(long)]
        ac: PowerModeArg,
        #[arg(long)]
        battery: PowerModeArg,
    },
}

#[derive(Debug, Subcommand)]
enum Setting {
    /// Enable or disable Battery Health Optimizer.
    Charge {
        state: OnOff,
        #[arg(long, value_parser = clap::value_parser!(u8).range(50..=80))]
        threshold: u8,
    },
    /// Select a firmware power preset.
    Power { mode: PowerModeArg },
    /// Set explicit boost levels in custom power mode.
    Custom {
        #[arg(long, value_parser = clap::value_parser!(u8).range(0..=3))]
        cpu: u8,
        #[arg(long, value_parser = clap::value_parser!(u8).range(0..=2))]
        gpu: u8,
    },
    /// Set the internal panel refresh rate to a mode exposed by Hyprland.
    Refresh { hz: u32 },
    /// Select automatic cooling or the verified 5000 RPM maximum setpoint.
    Fan { mode: FanModeArg },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum PowerModeArg {
    Balanced,
    Gaming,
    Creator,
    Silent,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum OnOff {
    On,
    Off,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum FanModeArg {
    Auto,
    Max,
}

impl OnOff {
    fn enabled(self) -> bool {
        matches!(self, Self::On)
    }
}

impl From<PowerModeArg> for PowerMode {
    fn from(value: PowerModeArg) -> Self {
        match value {
            PowerModeArg::Balanced => Self::Balanced,
            PowerModeArg::Gaming => Self::Gaming,
            PowerModeArg::Creator => Self::Creator,
            PowerModeArg::Silent => Self::Silent,
        }
    }
}

fn main() {
    if let Err(error) = run(Cli::parse()) {
        eprintln!(
            "{}",
            truncate_utf8(&error.to_string(), MAX_STDERR_BYTES - 1)
        );
        std::process::exit(1);
    }
}

fn run(cli: Cli) -> Result<()> {
    match cli.command {
        Command::Status => print_json(&status::collect()),
        Command::Set { setting } => match setting {
            Setting::Charge { state, threshold } => {
                let device = BladeHid::discover()?;
                print_json(&device.set_battery_health(state.enabled(), threshold)?)
            }
            Setting::Power { mode } => {
                let device = BladeHid::discover()?;
                print_json(&device.set_power_mode(mode.into())?)
            }
            Setting::Custom { cpu, gpu } => {
                let device = BladeHid::discover()?;
                print_json(&device.set_custom(cpu, gpu)?)
            }
            Setting::Refresh { hz } => print_json(&display::set_internal_refresh(hz)?),
            Setting::Fan { mode } => {
                let device = BladeHid::discover()?;
                match mode {
                    FanModeArg::Auto => print_json(&device.set_fan_auto()?),
                    FanModeArg::Max => print_json(&device.set_fan_max()?),
                }
            }
        },
        Command::Preferences { action } => match action {
            PreferencesAction::Show => print_json(&preferences::load()?),
            PreferencesAction::Display {
                enabled,
                ac,
                battery,
            } => {
                let mut value = preferences::load()?;
                value.display = preferences::PowerAware {
                    enabled: enabled.enabled(),
                    ac,
                    battery,
                };
                if value.display.enabled {
                    preferences::validate_display_targets(&value)?;
                }
                preferences::save(&value)?;
                print_json(&preferences::reconcile()?)
            }
            PreferencesAction::Power {
                enabled,
                ac,
                battery,
            } => {
                let mut value = preferences::load()?;
                value.power = preferences::PowerAware {
                    enabled: enabled.enabled(),
                    ac: ac.into(),
                    battery: battery.into(),
                };
                preferences::save(&value)?;
                print_json(&preferences::reconcile()?)
            }
        },
        Command::Reconcile => print_json(&preferences::reconcile()?),
    }
}

fn print_json(value: &impl Serialize) -> Result<()> {
    let json = serde_json::to_string(value).expect("serializing known output types cannot fail");
    if json.len() + 1 > MAX_STDOUT_BYTES {
        return Err(omarchy_razer_blade::error::Error::InvalidArgument(
            "serialized output exceeds 65536 bytes".into(),
        ));
    }
    println!("{json}");
    Ok(())
}

fn truncate_utf8(value: &str, maximum_bytes: usize) -> &str {
    if value.len() <= maximum_bytes {
        return value;
    }
    let mut end = maximum_bytes;
    while !value.is_char_boundary(end) {
        end -= 1;
    }
    &value[..end]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fv_utf8_prefix() {
        // One representative of each UTF-8 width, all words up to length five.
        for length in 0..=5 {
            for mut code in 0..4usize.pow(length) {
                let word: String = (0..length)
                    .map(|_| {
                        let ch = ['a', 'é', '明', '🌱'][code % 4];
                        code /= 4;
                        ch
                    })
                    .collect();
                for budget in 0..=word.len() + 1 {
                    let prefix = truncate_utf8(&word, budget);
                    assert!(word.starts_with(prefix) && prefix.len() <= budget);
                    if let Some(next) = word[prefix.len()..].chars().next() {
                        assert!(prefix.len() + next.len_utf8() > budget);
                    }
                }
            }
        }
        for ch in ['a', 'é', '明', '🌱'] {
            let value = ch.to_string().repeat(MAX_STDERR_BYTES);
            for limit in MAX_STDERR_BYTES - 4..=MAX_STDERR_BYTES {
                assert_eq!(
                    truncate_utf8(&value, limit),
                    ch.to_string().repeat(limit / ch.len_utf8())
                );
            }
        }
    }
}
