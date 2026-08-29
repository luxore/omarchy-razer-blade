# Razer Blade Control for Omarchy

Native Razer Blade controls in the Omarchy bar, backed by a small Rust CLI.

![Razer Blade Control panel](preview.png)

The panel exposes:

- Razer firmware power presets: Balanced, Gaming, Creator, and Silent
- Cooling mode: firmware-managed Auto or a fixed 5000 RPM Max setpoint
- Internal display refresh rate, using the modes Hyprland reports
- Battery Health Optimizer state and charge threshold
- Optional AC/battery automation for display refresh and Blade firmware profiles

Polychromatic remains the single owner of keyboard RGB, keyboard brightness, and lid-logo lighting. This project deliberately does not duplicate those controls.

## Hardware support

The initial release supports the Razer Blade 15 (2023), USB ID `1532:029e`. The udev rule is restricted to that exact device.

Auto/Max fan control reads the firmware's mode and both zone setpoints after every write. Auto leaves temperature control with the laptop firmware; Max fixes both zones at 5000 RPM.

Power-aware preferences are disabled by default. When enabled, the already-loaded bar plugin reconciles them at shell startup and whenever UPower reports an AC/battery transition. It does not install a daemon, background service, or boot hook. Blade profiles control Razer firmware; Omarchy power profiles remain an independent operating-system layer.

## Requirements

- Omarchy Quattro 4.0 or newer
- Rust 1.92 or newer
- `hyprctl` (included with Omarchy)
- Razer Blade 15 (2023), USB ID `1532:029e`

## Install

```bash
omarchy plugin add https://github.com/luxore/omarchy-razer-blade.git --yes
cd "$HOME/.config/omarchy/plugins/io.github.luxore.razer-blade"
cargo build --locked --release
install -Dm0755 target/release/razer-blade "$HOME/.local/bin/razer-blade"
sudo ./scripts/install-udev-rule
omarchy plugin enable io.github.luxore.razer-blade --section right
omarchy restart shell
```

The scoped udev rule gives the active local session access to the laptop HID interface. Runtime changes do not invoke `sudo` or Polkit.

## Remove

Disable the plugin first, then remove the device rule, CLI, and checkout:

```bash
omarchy plugin disable io.github.luxore.razer-blade
sudo "$HOME/.config/omarchy/plugins/io.github.luxore.razer-blade/scripts/uninstall-udev-rule"
rm -- "$HOME/.local/bin/razer-blade"
omarchy plugin remove io.github.luxore.razer-blade --yes
omarchy restart shell
```

Preferences are intentionally preserved in `~/.config/omarchy-razer-blade`. Remove that directory separately if you do not want to keep them.

## CLI

Every mutation performs an immediate readback and fails if the requested value is not confirmed.

```bash
razer-blade status
razer-blade set power balanced
razer-blade set power gaming
razer-blade set custom --cpu 1 --gpu 1
razer-blade set fan auto
razer-blade set fan max
razer-blade set charge off --threshold 80
razer-blade set refresh 240
razer-blade preferences show
razer-blade preferences display --enabled on --ac 240 --battery 60
razer-blade preferences power --enabled on --ac balanced --battery silent
razer-blade reconcile
```

`razer-blade status` returns one stable JSON document for the device, battery health, firmware power, fan mode/setpoints, display, live power source, and preferences. Preferences are stored at `$XDG_CONFIG_HOME/omarchy-razer-blade/preferences.json`, or `~/.config/omarchy-razer-blade/preferences.json` when `XDG_CONFIG_HOME` is unset.

## Development

```bash
cargo test
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
cargo build --release
qmlformat -i Panel.qml ControlsPane.qml PreferencesPane.qml
qmllint -I /usr/share/omarchy/shell Panel.qml ControlsPane.qml PreferencesPane.qml
omarchy plugin validate .
```

## Attribution and trademarks

The Razer feature-report implementation is derived from the GPL-2.0-only `Razer-Linux/razer-laptop-control-no-dkms` project. The Razer icon is from Simple Icons and distributed under CC0 1.0.

Razer and the triple-headed snake logo are trademarks of Razer Inc. This project is independent and is not affiliated with or endorsed by Razer Inc. Polychromatic and OpenRazer are separate projects and are not bundled here.

## License

GPL-2.0-only. See `LICENSE`.
